use crate::state;
use slotmap::new_key_type;

new_key_type! { pub struct BlockId; }

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Paragraph(state::ParagraphState),
    AtxHeading(state::AtxHeadingState),
    SetextHeading(state::SetextHeadingState),
    ThematicBreak(state::ThematicBreakState),
    CodeBlock(state::CodeBlockState),
    HtmlBlock(state::HtmlBlockState),
    LinkReferenceDefinition(state::LinkReferenceDefinitionState),
    MathBlock(state::MathBlockState),
    Frontmatter(state::FrontmatterState),
    Diagram(state::DiagramState),
    TableCell(state::TableCellState),
    BlockQuote(Option<state::BlockQuoteMeta>),
    GithubAlert(state::GithubAlertMeta),
    OrderList(state::OrderListMeta),
    BulletList(state::BulletListMeta),
    Table,
    TaskList(state::TaskListMeta),
    TaskListItem(state::TaskListItemMeta),
    ListItem(Option<state::ListItemMeta>),
    TableRow,
    Footnote(state::FootnoteBlockMeta),
}

impl NodeKind {
    pub fn is_leaf(&self) -> bool {
        matches!(
            self,
            NodeKind::Paragraph(_)
                | NodeKind::AtxHeading(_)
                | NodeKind::SetextHeading(_)
                | NodeKind::ThematicBreak(_)
                | NodeKind::CodeBlock(_)
                | NodeKind::HtmlBlock(_)
                | NodeKind::LinkReferenceDefinition(_)
                | NodeKind::MathBlock(_)
                | NodeKind::Frontmatter(_)
                | NodeKind::Diagram(_)
                | NodeKind::TableCell(_)
        )
    }

    pub fn into_state(self, children: Vec<state::State>) -> state::State {
        match self {
            NodeKind::Paragraph(s) => state::State::Paragraph(s),
            NodeKind::AtxHeading(s) => state::State::AtxHeading(s),
            NodeKind::SetextHeading(s) => state::State::SetextHeading(s),
            NodeKind::ThematicBreak(s) => state::State::ThematicBreak(s),
            NodeKind::CodeBlock(s) => state::State::CodeBlock(s),
            NodeKind::HtmlBlock(s) => state::State::HtmlBlock(s),
            NodeKind::LinkReferenceDefinition(s) => state::State::LinkReferenceDefinition(s),
            NodeKind::MathBlock(s) => state::State::MathBlock(s),
            NodeKind::Frontmatter(s) => state::State::Frontmatter(s),
            NodeKind::Diagram(s) => state::State::Diagram(s),
            NodeKind::TableCell(s) => state::State::TableCell(s),
            NodeKind::BlockQuote(meta) => {
                state::State::BlockQuote(state::BlockQuoteState { meta, children })
            }
            NodeKind::GithubAlert(meta) => {
                state::State::GithubAlert(state::GithubAlertState { meta, children })
            }
            NodeKind::OrderList(meta) => {
                state::State::OrderList(state::OrderListState { meta, children })
            }
            NodeKind::BulletList(meta) => {
                state::State::BulletList(state::BulletListState { meta, children })
            }
            NodeKind::Table => state::State::Table(state::TableState { children }),
            NodeKind::TaskList(meta) => {
                state::State::TaskList(state::TaskListState { meta, children })
            }
            NodeKind::TaskListItem(meta) => {
                state::State::TaskListItem(state::TaskListItemState { meta, children })
            }
            NodeKind::ListItem(meta) => {
                state::State::ListItem(state::ListItemState { meta, children })
            }
            NodeKind::TableRow => state::State::TableRow(state::TableRowState { children }),
            NodeKind::Footnote(meta) => {
                state::State::Footnote(state::FootnoteState { meta, children })
            }
        }
    }
}

impl state::State {
    pub fn into_node_kind(self) -> (NodeKind, Vec<state::State>) {
        match self {
            state::State::Paragraph(s) => (NodeKind::Paragraph(s), vec![]),
            state::State::AtxHeading(s) => (NodeKind::AtxHeading(s), vec![]),
            state::State::SetextHeading(s) => (NodeKind::SetextHeading(s), vec![]),
            state::State::ThematicBreak(s) => (NodeKind::ThematicBreak(s), vec![]),
            state::State::CodeBlock(s) => (NodeKind::CodeBlock(s), vec![]),
            state::State::HtmlBlock(s) => (NodeKind::HtmlBlock(s), vec![]),
            state::State::LinkReferenceDefinition(s) => {
                (NodeKind::LinkReferenceDefinition(s), vec![])
            }
            state::State::MathBlock(s) => (NodeKind::MathBlock(s), vec![]),
            state::State::Frontmatter(s) => (NodeKind::Frontmatter(s), vec![]),
            state::State::Diagram(s) => (NodeKind::Diagram(s), vec![]),
            state::State::TableCell(s) => (NodeKind::TableCell(s), vec![]),
            state::State::BlockQuote(s) => (NodeKind::BlockQuote(s.meta), s.children),
            state::State::GithubAlert(s) => (NodeKind::GithubAlert(s.meta), s.children),
            state::State::OrderList(s) => (NodeKind::OrderList(s.meta), s.children),
            state::State::BulletList(s) => (NodeKind::BulletList(s.meta), s.children),
            state::State::Table(s) => (NodeKind::Table, s.children),
            state::State::TaskList(s) => (NodeKind::TaskList(s.meta), s.children),
            state::State::TaskListItem(s) => (NodeKind::TaskListItem(s.meta), s.children),
            state::State::ListItem(s) => (NodeKind::ListItem(s.meta), s.children),
            state::State::TableRow(s) => (NodeKind::TableRow, s.children),
            state::State::Footnote(s) => (NodeKind::Footnote(s.meta), s.children),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub parent: Option<BlockId>,
    pub children: Vec<BlockId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeError {
    UnknownBlock,
    Cycle,
}
impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeError::UnknownBlock => write!(f, "Unknown block ID"),
            TreeError::Cycle => write!(f, "Cycle detected"),
        }
    }
}
impl std::error::Error for TreeError {}

#[derive(Debug, Clone)]
pub struct Document {
    nodes: slotmap::SlotMap<BlockId, Node>,
    root_children: Vec<BlockId>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            nodes: slotmap::SlotMap::with_key(),
            root_children: Vec::new(),
        }
    }

    fn add_subtree(&mut self, state: state::State) -> BlockId {
        let (kind, children) = state.into_node_kind();
        let id = self.nodes.insert(Node {
            kind,
            parent: None,
            children: Vec::new(),
        });
        for child in children {
            let child_id = self.add_subtree(child);
            self.nodes[id].children.push(child_id);
            self.nodes[child_id].parent = Some(id);
        }
        id
    }

    pub fn from_states(states: Vec<state::State>) -> Self {
        let mut doc = Self::new();
        for state in states {
            let id = doc.add_subtree(state);
            doc.root_children.push(id);
        }
        doc
    }

    fn collect_state(&self, id: BlockId) -> state::State {
        let node = self.nodes.get(id).expect("internal error: missing node");
        let children: Vec<state::State> = node
            .children
            .iter()
            .map(|&c| self.collect_state(c))
            .collect();
        node.kind.clone().into_state(children)
    }

    pub fn to_states(&self) -> Vec<state::State> {
        let mut res = Vec::new();
        for id in &self.root_children {
            res.push(self.collect_state(*id));
        }
        res
    }

    pub fn get(&self, id: BlockId) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn parent(&self, id: BlockId) -> Option<BlockId> {
        self.nodes.get(id).and_then(|n| n.parent)
    }

    pub fn children(&self, parent: Option<BlockId>) -> &[BlockId] {
        match parent {
            Some(pid) => self
                .nodes
                .get(pid)
                .map(|n| n.children.as_slice())
                .unwrap_or(&[]),
            None => self.root_children.as_slice(),
        }
    }

    pub fn index_in_parent(&self, id: BlockId) -> Option<usize> {
        let pid = self.parent(id)?;
        self.nodes
            .get(pid)
            .and_then(|n| n.children.iter().position(|&c| c == id))
    }

    pub fn path(&self, id: BlockId) -> Vec<usize> {
        let mut p = Vec::new();
        let mut current = id;
        while let Some(pid) = self.parent(current) {
            if let Some(idx) = self
                .nodes
                .get(pid)
                .and_then(|n| n.children.iter().position(|&c| c == current))
            {
                p.push(idx);
                current = pid;
            } else {
                break;
            }
        }
        if let Some(idx) = self.root_children.iter().position(|&c| c == current) {
            p.push(idx);
        }
        p.reverse();
        p
    }

    pub fn id_at_path(&self, path: &[usize]) -> Option<BlockId> {
        if path.is_empty() {
            return None;
        }
        let mut current_id = *self.root_children.get(path[0])?;
        for &idx in &path[1..] {
            let node = self.nodes.get(current_id)?;
            if idx >= node.children.len() {
                return None;
            }
            current_id = node.children[idx];
        }
        Some(current_id)
    }

    pub fn leaves_in_order(&self) -> impl Iterator<Item = BlockId> + '_ {
        let mut stack = self.root_children.clone();
        std::iter::from_fn(move || {
            while let Some(id) = stack.pop() {
                if let Some(node) = self.nodes.get(id) {
                    if node.kind.is_leaf() {
                        return Some(id);
                    }
                    for child_id in node.children.iter().rev() {
                        stack.push(*child_id);
                    }
                }
            }
            None
        })
    }

    pub fn text(&self, id: BlockId) -> Option<&str> {
        let node = self.nodes.get(id)?;
        match &node.kind {
            NodeKind::Paragraph(s) => Some(&s.text),
            NodeKind::AtxHeading(s) => Some(&s.text),
            NodeKind::SetextHeading(s) => Some(&s.text),
            NodeKind::ThematicBreak(s) => Some(&s.text),
            NodeKind::CodeBlock(s) => Some(&s.text),
            NodeKind::HtmlBlock(s) => Some(&s.text),
            NodeKind::LinkReferenceDefinition(s) => Some(&s.text),
            NodeKind::MathBlock(s) => Some(&s.text),
            NodeKind::Frontmatter(s) => Some(&s.text),
            NodeKind::Diagram(s) => Some(&s.text),
            NodeKind::TableCell(s) => Some(&s.text),
            _ => None,
        }
    }

    pub fn text_mut(&mut self, id: BlockId) -> Option<&mut String> {
        let node = self.nodes.get_mut(id)?;
        match &mut node.kind {
            NodeKind::Paragraph(s) => Some(&mut s.text),
            NodeKind::AtxHeading(s) => Some(&mut s.text),
            NodeKind::SetextHeading(s) => Some(&mut s.text),
            NodeKind::ThematicBreak(s) => Some(&mut s.text),
            NodeKind::CodeBlock(s) => Some(&mut s.text),
            NodeKind::HtmlBlock(s) => Some(&mut s.text),
            NodeKind::LinkReferenceDefinition(s) => Some(&mut s.text),
            NodeKind::MathBlock(s) => Some(&mut s.text),
            NodeKind::Frontmatter(s) => Some(&mut s.text),
            NodeKind::Diagram(s) => Some(&mut s.text),
            NodeKind::TableCell(s) => Some(&mut s.text),
            _ => None,
        }
    }

    fn update_parents(&mut self, id: BlockId, parent: Option<BlockId>) {
        self.nodes[id].parent = parent;
        let children = self.nodes[id].children.clone();
        for child_id in children {
            self.nodes[child_id].parent = Some(id);
            self.update_parents(child_id, Some(id));
        }
    }

    pub fn insert_child(
        &mut self,
        parent: Option<BlockId>,
        index: usize,
        state: state::State,
    ) -> Result<BlockId, TreeError> {
        if let Some(pid) = parent
            && !self.nodes.contains_key(pid)
        {
            return Err(TreeError::UnknownBlock);
        }
        let id = self.add_subtree(state);
        let children = match parent {
            Some(pid) => &mut self.nodes.get_mut(pid).expect("parent validated").children,
            None => &mut self.root_children,
        };
        let idx = index.min(children.len());
        children.insert(idx, id);
        self.nodes[id].parent = parent;
        self.update_parents(id, parent);
        Ok(id)
    }

    pub fn remove(&mut self, id: BlockId) -> Option<state::State> {
        let node = self.nodes.get(id)?;
        let removed_state = self.collect_state(id);
        if let Some(pid) = node.parent {
            if let Some(parent_node) = self.nodes.get_mut(pid) {
                parent_node.children.retain(|&c| c != id);
            }
        } else {
            self.root_children.retain(|&c| c != id);
        }
        self.nodes.remove(id);
        Some(removed_state)
    }

    pub fn move_to(
        &mut self,
        id: BlockId,
        new_parent: Option<BlockId>,
        index: usize,
    ) -> Result<(), TreeError> {
        if !self.nodes.contains_key(id) {
            return Err(TreeError::UnknownBlock);
        }

        let is_descendant = |target: BlockId| -> bool {
            let mut current = target;
            while let Some(pid) = self.parent(current) {
                if pid == id {
                    return true;
                }
                current = pid;
            }
            false
        };

        if new_parent.is_some_and(|p| p == id || is_descendant(p)) {
            return Err(TreeError::Cycle);
        }
        if let Some(pid) = new_parent
            && !self.nodes.contains_key(pid)
        {
            return Err(TreeError::UnknownBlock);
        }

        // Detach
        if let Some(pid) = self.parent(id) {
            if let Some(node) = self.nodes.get_mut(pid) {
                node.children.retain(|&c| c != id);
            }
        } else {
            self.root_children.retain(|&c| c != id);
        }

        // Attach
        let children = match new_parent {
            Some(pid) => {
                let Some(node) = self.nodes.get_mut(pid) else {
                    return Err(TreeError::UnknownBlock);
                };
                &mut node.children
            }
            None => &mut self.root_children,
        };
        let idx = index.min(children.len());
        children.insert(idx, id);
        self.nodes[id].parent = new_parent;

        Ok(())
    }

    pub fn debug_validate(&self) -> Result<(), String> {
        for (id, node) in self.nodes.iter() {
            if let Some(pid) = node.parent {
                let parent_node = self.nodes.get(pid).ok_or(format!(
                    "Child {:?} has parent {:?} which doesn't exist",
                    id, pid
                ))?;
                if !parent_node.children.contains(&id) {
                    return Err(format!("Parent {:?} does not list child {:?}", pid, id));
                }
            } else {
                if !self.root_children.contains(&id) {
                    return Err(format!("Top-level node {:?} is not in root_children", id));
                }
            }
        }

        let mut visited = std::collections::HashSet::new();
        let mut stack = self.root_children.clone();
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                return Err(format!("Node {:?} is reachable more than once", id));
            }
            let node = self
                .nodes
                .get(id)
                .ok_or(format!("Node {:?} in tree but not in map?", id))?;
            for &child_id in &node.children {
                stack.push(child_id);
            }
        }
        if visited.len() != self.nodes.len() {
            return Err("Not all nodes are reachable from root".to_string());
        }

        for (id, node) in self.nodes.iter() {
            if node.kind.is_leaf() && !node.children.is_empty() {
                return Err(format!("Leaf node {:?} has children", id));
            }
        }

        for (id, node) in self.nodes.iter() {
            match &node.kind {
                NodeKind::Table => {
                    for &child_id in &node.children {
                        if !matches!(
                            self.nodes.get(child_id).map(|n| &n.kind),
                            Some(NodeKind::TableRow)
                        ) {
                            return Err(format!("Table {:?} contains non-TableRow child", id));
                        }
                    }
                }
                NodeKind::TableRow => {
                    for &child_id in &node.children {
                        if !matches!(
                            self.nodes.get(child_id).map(|n| &n.kind),
                            Some(NodeKind::TableCell(_))
                        ) {
                            return Err(format!("TableRow {:?} contains non-TableCell child", id));
                        }
                    }
                }
                NodeKind::BulletList(_) | NodeKind::OrderList(_) => {
                    for &child_id in &node.children {
                        if !matches!(
                            self.nodes.get(child_id).map(|n| &n.kind),
                            Some(NodeKind::ListItem(_))
                        ) {
                            return Err(format!("List {:?} contains non-ListItem child", id));
                        }
                    }
                }
                NodeKind::TaskList(_) => {
                    for &child_id in &node.children {
                        if !matches!(
                            self.nodes.get(child_id).map(|n| &n.kind),
                            Some(NodeKind::TaskListItem(_))
                        ) {
                            return Err(format!(
                                "TaskList {:?} contains non-TaskListItem child",
                                id
                            ));
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state;
    use proptest::prelude::*;

    #[cfg(feature = "testing")]
    #[test]
    fn golden_round_trip() {
        use crate::testing::{assert_json_eq, golden_ids, load_golden};
        let profiles = ["default", "all-extensions", "gitlab-math"];
        let mut count = 0;
        for profile in profiles {
            for id in golden_ids(profile, "state.json") {
                let states: Vec<state::State> = load_golden(profile, &id, "state.json");
                let doc = Document::from_states(states.clone());
                assert!(doc.debug_validate().is_ok(), "validate failed for {}", id);
                let recovered = doc.to_states();
                assert_json_eq(
                    &serde_json::to_value(&recovered).expect("serialize recovered"),
                    &serde_json::to_value(&states).expect("serialize states"),
                );
                count += 1;
            }
        }
        assert!(
            count >= 4000,
            "Expected at least 4000 documents, got {}",
            count
        );
    }

    #[test]
    fn remove_then_insert_restores() {
        let states = vec![state::State::BlockQuote(state::BlockQuoteState {
            meta: None,
            children: vec![state::State::BulletList(state::BulletListState {
                meta: state::BulletListMeta {
                    marker: "-".into(),
                    loose: false,
                },
                children: vec![state::State::ListItem(state::ListItemState {
                    meta: None,
                    children: vec![
                        state::State::Paragraph(state::ParagraphState {
                            text: "Para 1".into(),
                        }),
                        state::State::Paragraph(state::ParagraphState {
                            text: "Para 2".into(),
                        }),
                    ],
                })],
            })],
        })];
        let mut doc = Document::from_states(states.clone());

        let paras: Vec<(BlockId, Vec<usize>)> = doc
            .leaves_in_order()
            .filter_map(|id| {
                if matches!(
                    doc.get(id).expect("node exists").kind,
                    NodeKind::Paragraph(_)
                ) {
                    Some((id, doc.path(id)))
                } else {
                    None
                }
            })
            .collect();

        for (id, path) in &paras {
            let parent_path = path[..path.len() - 1].to_vec();
            let idx_in_parent = path[path.len() - 1];
            let parent_id = if parent_path.is_empty() {
                None
            } else {
                doc.id_at_path(&parent_path)
            };

            let removed = doc.remove(*id).expect("remove failed");
            let _new_id = doc
                .insert_child(parent_id, idx_in_parent, removed)
                .expect("insert failed");

            assert_eq!(
                doc.to_states(),
                states,
                "Mismatch after removing/inserting at path {:?}",
                path
            );
            assert!(doc.debug_validate().is_ok());
        }
    }

    #[test]
    fn path_round_trip_nested_list() {
        let states = vec![state::State::OrderList(state::OrderListState {
            meta: state::OrderListMeta {
                start: 1,
                loose: false,
                delimiter: state::ListDelimiter::Dot,
                style: None,
                source_markers: None,
            },
            children: vec![state::State::ListItem(state::ListItemState {
                meta: None,
                children: vec![state::State::OrderList(state::OrderListState {
                    meta: state::OrderListMeta {
                        start: 1,
                        loose: false,
                        delimiter: state::ListDelimiter::Dot,
                        style: None,
                        source_markers: None,
                    },
                    children: vec![state::State::ListItem(state::ListItemState {
                        meta: None,
                        children: vec![state::State::Paragraph(state::ParagraphState {
                            text: "Deep".into(),
                        })],
                    })],
                })],
            })],
        })];
        let doc = Document::from_states(states);

        let mut all_nodes_paths = Vec::new();
        let mut stack = doc.root_children.clone();
        while let Some(id) = stack.pop() {
            all_nodes_paths.push(doc.path(id));
            if let Some(node) = doc.get(id) {
                for &child_id in node.children.iter().rev() {
                    stack.push(child_id);
                }
            }
        }

        for p in &all_nodes_paths {
            let id = doc
                .id_at_path(p)
                .unwrap_or_else(|| panic!("id_at_path({:?}) should be Some", p));
            assert_eq!(doc.path(id), *p, "path round trip failed for {:?}", p);
        }
        assert_eq!(doc.id_at_path(&[99]), None);
    }

    #[test]
    fn move_to_rejects_cycle() {
        let states = vec![state::State::BlockQuote(state::BlockQuoteState {
            meta: None,
            children: vec![state::State::Paragraph(state::ParagraphState {
                text: "Child".into(),
            })],
        })];
        let mut doc = Document::from_states(states.clone());
        let quote_node = doc.get(doc.root_children[0]).expect("quote exists");
        let child_id = quote_node.children[0];

        let res = doc.move_to(child_id, Some(child_id), 0);
        assert_eq!(res, Err(TreeError::Cycle));
        assert_eq!(doc.to_states(), states);
    }

    #[test]
    fn insert_child_unknown_parent_is_error() {
        let states = vec![state::State::Paragraph(state::ParagraphState {
            text: "Para".into(),
        })];
        let mut doc = Document::from_states(states.clone());
        let stale_id = doc.root_children[0];
        doc.remove(stale_id).expect("remove");

        let before_states = doc.to_states();
        let res = doc.insert_child(
            Some(stale_id),
            0,
            state::State::Paragraph(state::ParagraphState { text: "New".into() }),
        );
        assert_eq!(res, Err(TreeError::UnknownBlock));
        assert_eq!(doc.to_states(), before_states);
        assert!(doc.debug_validate().is_ok());
    }

    fn initial_doc() -> Document {
        Document::from_states(vec![
            state::State::BlockQuote(state::BlockQuoteState {
                meta: None,
                children: vec![state::State::BulletList(state::BulletListState {
                    meta: state::BulletListMeta {
                        marker: "-".into(),
                        loose: false,
                    },
                    children: vec![
                        state::State::ListItem(state::ListItemState {
                            meta: None,
                            children: vec![state::State::Paragraph(state::ParagraphState {
                                text: "L1P1".into(),
                            })],
                        }),
                        state::State::ListItem(state::ListItemState {
                            meta: None,
                            children: vec![state::State::Paragraph(state::ParagraphState {
                                text: "L2P1".into(),
                            })],
                        }),
                    ],
                })],
            }),
            state::State::Paragraph(state::ParagraphState {
                text: "Top1".into(),
            }),
            state::State::Paragraph(state::ParagraphState {
                text: "Top2".into(),
            }),
        ])
    }

    fn all_ids(doc: &Document) -> Vec<BlockId> {
        let mut ids = Vec::new();
        let mut stack = doc.children(None).to_vec();
        while let Some(id) = stack.pop() {
            ids.push(id);
            if let Some(node) = doc.get(id) {
                for &child_id in node.children.iter().rev() {
                    stack.push(child_id);
                }
            }
        }
        ids
    }

    fn paragraph_ids(doc: &Document) -> Vec<BlockId> {
        all_ids(doc)
            .into_iter()
            .filter(|id| {
                matches!(
                    doc.get(*id).expect("node exists").kind,
                    NodeKind::Paragraph(_)
                )
            })
            .collect()
    }

    fn container_ids(doc: &Document) -> Vec<Option<BlockId>> {
        let mut containers = vec![None];
        for id in all_ids(doc) {
            if matches!(
                doc.get(id).expect("node exists").kind,
                NodeKind::BlockQuote(_)
                    | NodeKind::ListItem(_)
                    | NodeKind::GithubAlert(_)
                    | NodeKind::Footnote(_)
                    | NodeKind::TaskListItem(_)
            ) {
                containers.push(Some(id));
            }
        }
        containers
    }

    proptest! {
        #[test]
        fn random_ops_keep_invariants(ops in prop::collection::vec((0u8..3, any::<u16>(), any::<u16>()), 0..30)) {
            let mut doc = initial_doc();
            for &(op, a, b) in &ops {
                let paras = paragraph_ids(&doc);
                let containers = container_ids(&doc);

                match op {
                    0 => {
                        let c_idx = (a as usize) % containers.len();
                        let parent = containers[c_idx];
                        let children_len = parent.map_or(doc.root_children.len(), |p| doc.get(p).expect("node exists").children.len());
                        let idx = (b as usize) % (children_len + 1);
                        let _ = doc.insert_child(parent, idx, state::State::Paragraph(state::ParagraphState { text: "New".into() })).expect("insert failed");
                    }
                    1 => {
                        if !paras.is_empty() {
                            let p_idx = (a as usize) % paras.len();
                            let removed_id = paras[p_idx];
                            doc.remove(removed_id).expect("remove failed");
                        }
                    }
                    2 if !paras.is_empty() => {
                        let p_idx = (a as usize) % paras.len();
                        let move_id = paras[p_idx];
                        let c_idx = (b as usize) % containers.len();
                        let new_parent = containers[c_idx];
                        let children_len = new_parent.map_or(doc.root_children.len(), |p| doc.get(p).expect("node exists").children.len());
                        let idx = (a as usize) % (children_len + 1);
                        prop_assert!(doc.move_to(move_id, new_parent, idx).is_ok(), "move should succeed");
                    }
                    _ => {}
                }
                prop_assert!(doc.debug_validate().is_ok(), "validate failed after op {}", op);
            }
            prop_assert_eq!(Document::from_states(doc.to_states()).to_states(), doc.to_states());
        }
    }
}
