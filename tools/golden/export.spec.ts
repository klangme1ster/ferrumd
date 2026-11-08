// @vitest-environment happy-dom
// Golden exporter: runs inside a temporary checkout of the pinned upstream, never in this repo.
// Inputs (env): GOLDEN_OUT = output directory, GOLDEN_CORPUS = directory with extra *.md files.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
// @ts-expect-error commonmark-spec is plain CommonJS w/o types
import cms from 'commonmark-spec';
import { describe, expect, it } from 'vitest';
import { tokenizer } from '../../src/inline/lexer';
import { MarkdownToState } from '../../src/state/markdownToState';
import StateToMarkdown from '../../src/state/stateToMarkdown';

interface IDoc {
    id: string;
    markdown: string;
}

interface IProfile {
    name: string;
    state: Record<string, boolean>;
    fancyLists: boolean;
}

const here = path.dirname(fileURLToPath(import.meta.url));
const specDir = path.join(here, '..', 'spec');

function requireEnv(name: string): string {
    const value = process.env[name];
    if (!value)
        throw new Error(`Missing environment variable ${name}`);
    return value;
}

const OUT = requireEnv('GOLDEN_OUT');
const CORPUS = requireEnv('GOLDEN_CORPUS');

// Upstream DEFAULT_OPTIONS of MarkdownToState (markdownToState.ts).
const DEFAULT_STATE_OPTIONS = {
    footnote: false,
    texMathDollars: true,
    texMathGfm: false,
    texMathSingleBackslash: false,
    texMathDoubleBackslash: false,
    trimUnnecessaryCodeBlockEmptyLines: false,
    frontMatter: true,
    multilineBlockquote: false,
};

const PROFILES: IProfile[] = [
    { name: 'default', state: {}, fancyLists: false },
    {
        name: 'all-extensions',
        state: {
            footnote: true,
            texMathDollars: true,
            texMathGfm: true,
            texMathSingleBackslash: true,
            texMathDoubleBackslash: true,
            githubAlerts: true,
            multilineBlockquote: true,
            fancyLists: true,
        },
        fancyLists: true,
    },
    { name: 'gitlab-math', state: { texMathGfm: true }, fancyLists: false },
];

function pad(n: number): string {
    return String(n).padStart(4, '0');
}

function walkMarkdown(dir: string, base = dir): string[] {
    if (!fs.existsSync(dir))
        return [];
    const out: string[] = [];
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory())
            out.push(...walkMarkdown(full, base));
        else if (entry.name.endsWith('.md'))
            out.push(path.relative(base, full).split(path.sep).join('/'));
    }
    return out.sort();
}

// The spec files write a tab as U+2192, as the official CommonMark test runner expects it to be replaced.
function specInput(markdown: string): string {
    return markdown.replaceAll('\u2192', '\t');
}

function collectDocs(): IDoc[] {
    const docs: IDoc[] = [];
    for (const ex of cms.tests as Array<{ markdown: string; number: number }>)
        docs.push({ id: `cm-0.31/${pad(ex.number)}`, markdown: specInput(ex.markdown) });

    const gfm = JSON.parse(fs.readFileSync(path.join(specDir, 'fixtures', 'gfm-spec-0.29-gfm.json'), 'utf8')) as Array<{ markdown: string; number: number }>;
    for (const ex of gfm)
        docs.push({ id: `gfm-0.29/${pad(ex.number)}`, markdown: specInput(ex.markdown) });

    const rtDir = path.join(specDir, 'fixtures', 'marktext-round-trip');
    for (const rel of walkMarkdown(rtDir))
        docs.push({ id: `round-trip/${rel.replace(/\.md$/, '')}`, markdown: fs.readFileSync(path.join(rtDir, rel), 'utf8') });

    for (const rel of walkMarkdown(CORPUS))
        docs.push({ id: `corpus/${rel.replace(/\.md$/, '')}`, markdown: fs.readFileSync(path.join(CORPUS, rel), 'utf8') });

    return docs.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

// Recursively sorts object keys, drops the circular `parent` / `parentContext` links and adds
// `range16` (the UTF-16 range upstream reports as `range`) next to every `range`.
function normalize(value: unknown): unknown {
    if (Array.isArray(value))
        return value.map(normalize);
    if (value !== null && typeof value === 'object') {
        const src = value as Record<string, unknown>;
        const out: Record<string, unknown> = {};
        for (const key of Object.keys(src).sort()) {
            if (key === 'parent' || key === 'parentContext')
                continue;
            out[key] = normalize(src[key]);
            if (key === 'range')
                out.range16 = normalize(src[key]);
        }
        return Object.fromEntries(Object.entries(out).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
    }
    return value;
}

function toJson(value: unknown): string {
    return `${JSON.stringify(normalize(value), null, 2)}\n`;
}

type Json = Record<string, unknown>;

const INLINE_PROFILE: Record<string, string> = {
    'paragraph': 'paragraph',
    'atx-heading': 'atx-heading',
    'setext-heading': 'setext-heading',
    'thematic-break': 'thematic-break',
    'table.cell': 'table-cell',
};

function collectLeaves(states: Json[], prefix: number[], out: Array<{ path: number[]; profile: string; text: string }>) {
    states.forEach((state, index) => {
        const here = [...prefix, index];
        const name = String(state.name);
        const profile = INLINE_PROFILE[name];
        if (profile !== undefined && typeof state.text === 'string')
            out.push({ path: here, profile, text: state.text });
        if (Array.isArray(state.children))
            collectLeaves(state.children as Json[], here, out);
    });
}

function write(file: string, content: string) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
}

describe('golden export', () => {
    it('writes goldens for every corpus document and profile', () => {
        const docs = collectDocs();
        const manifest: Record<string, string[]> = {};

        for (const profile of PROFILES) {
            const stateOptions = { ...DEFAULT_STATE_OPTIONS, ...profile.state };
            const features = {
                cjkEmphasis: true,
                superSubScript: true,
                footnote: Boolean(stateOptions.footnote),
                texMathDollars: Boolean(stateOptions.texMathDollars),
                texMathGfm: Boolean(stateOptions.texMathGfm),
                texMathSingleBackslash: Boolean(stateOptions.texMathSingleBackslash),
                texMathDoubleBackslash: Boolean(stateOptions.texMathDoubleBackslash),
                highlightSyntax: false,
                inlineDiff: false,
            };
            manifest[profile.name] = [];

            for (const doc of docs) {
                const base = path.join(OUT, profile.name, doc.id);
                const states = new MarkdownToState(stateOptions).generate(doc.markdown);
                const exported = new StateToMarkdown({ listIndentation: 1, fancyLists: profile.fancyLists }).generate(states);

                const leaves: Array<{ path: number[]; profile: string; text: string }> = [];
                collectLeaves(states as unknown as Json[], [], leaves);
                const inline = leaves.map(leaf => ({
                    path: leaf.path,
                    profile: leaf.profile,
                    text: leaf.text,
                    tokens: tokenizer(leaf.text, { profile: leaf.profile as never, options: features }),
                }));

                write(`${base}.state.json`, toJson(states));
                write(`${base}.export.md`, exported);
                write(`${base}.inline.json`, toJson(inline));
                manifest[profile.name].push(doc.id);
            }
        }

        write(path.join(OUT, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
        expect(Object.keys(manifest).length).toBe(PROFILES.length);
    });
});
