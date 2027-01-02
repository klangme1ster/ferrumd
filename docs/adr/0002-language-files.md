# ADR 0002: Languages for syntax colors are described by text files

## Status
Proposed (2027-01-02)

## Context
Code files and code blocks should have syntax colors. The program must stay small and start fast, must
not become a code editor, and users should be able to add a language without building the program.

## Decision
1. **One small lexer** (`languages.rs`) knows comments, strings, numbers, words, keys and tags. A line is
   colored on its own, given one byte of state from the line before. Only lines on the screen are colored;
   the states of all lines of a source are kept, and after a change recomputed until they agree again.
2. **Languages are data**: `key value` lines like those of the state file. Those of the program are one
   embedded file, read when a language is first needed. Files in `languages/` beside the state file go first.
   Unknown and damaged lines are ignored, so that later versions can add keys.
3. **Three more colors** in each theme: keyword, string, number. Comments are muted, keys look like links.

Rejected: `syntect` (regular expression grammars, several MB, slow first use); `tree-sitter` (C code, one
parser per language); TextMate or other existing grammar files (need a regular expression engine with
look-around, and are far more complex than the result needs).

## Consequences
- No new dependency. Colors are approximate: no nested languages, no here-documents, no regular expression
  literals, no function or type names.
- The keys of the format are an interface to users' files: they may be added to, but not change their meaning.
