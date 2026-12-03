//! What an export says, as a tree, so a file that is not a web page can be made from it.
//!
//! The Markdown is read once, into the page `export` makes, and that page, which is made here
//! from a small known set of tags, is read back into blocks and runs of words. That way a book
//! made as an ePub, a Word file, or a PDF has exactly the paragraphs, lists, tables, and links the
//! printed page has, and there is one reader of Markdown, not four.

/// A run of words.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Em(Vec<Inline>),
    Del(Vec<Inline>),
    Mark(Vec<Inline>),
    Code(String),
    Link { href: String, kids: Vec<Inline> },
    Image { src: String, alt: String },
    Break,
}

/// How a table column lines its words up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

/// A list item: whether it is a task and done, and what it holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Item {
    pub check: Option<bool>,
    pub blocks: Vec<Block>,
}

/// A piece of the page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Block {
    Heading(u8, Vec<Inline>),
    Para(Vec<Inline>),
    Quote(Vec<Block>),
    Code(String),
    Rule,
    List {
        ordered: bool,
        start: u32,
        items: Vec<Item>,
    },
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        aligns: Vec<Align>,
    },
}

#[derive(Debug)]
enum Token {
    Open(String, Vec<(String, String)>),
    Close(String),
    Text(String),
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Cut the page into tags and text. The page is made by `export`, so a tag is `<name attr="x">`
/// with the values escaped, and a bare `<` in a word is `&lt;`.
fn tokens(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('<') {
            let Some(end) = after.find('>') else {
                out.push(Token::Text(unescape(rest)));
                break;
            };
            let inner = after.get(..end).unwrap_or("");
            rest = after.get(end + 1..).unwrap_or("");
            if let Some(name) = inner.strip_prefix('/') {
                out.push(Token::Close(name.trim().to_ascii_lowercase()));
            } else {
                let inner = inner.trim_end_matches('/');
                let (name, attrs) = split_tag(inner);
                out.push(Token::Open(name, attrs));
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            out.push(Token::Text(unescape(rest.get(..end).unwrap_or(""))));
            rest = rest.get(end..).unwrap_or("");
        }
    }
    out
}

/// `a href="x" b` as the name and the attributes.
fn split_tag(inner: &str) -> (String, Vec<(String, String)>) {
    let inner = inner.trim();
    let name_end = inner
        .find(|ch: char| ch.is_whitespace())
        .unwrap_or(inner.len());
    let name = inner.get(..name_end).unwrap_or("").to_ascii_lowercase();
    let mut rest = inner.get(name_end..).unwrap_or("").trim_start();
    let mut attrs = Vec::new();
    while !rest.is_empty() {
        let key_end = rest
            .find(|ch: char| ch == '=' || ch.is_whitespace())
            .unwrap_or(rest.len());
        let key = rest.get(..key_end).unwrap_or("").to_ascii_lowercase();
        rest = rest.get(key_end..).unwrap_or("").trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            if let Some(quoted) = after.strip_prefix('"') {
                let close = quoted.find('"').unwrap_or(quoted.len());
                value = unescape(quoted.get(..close).unwrap_or(""));
                rest = quoted.get(close + 1..).unwrap_or("").trim_start();
            } else {
                let close = after
                    .find(|ch: char| ch.is_whitespace())
                    .unwrap_or(after.len());
                value = unescape(after.get(..close).unwrap_or(""));
                rest = after.get(close..).unwrap_or("").trim_start();
            }
        }
        if !key.is_empty() {
            attrs.push((key, value));
        }
    }
    (name, attrs)
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// Tags that are a block on their own, which end a run of words.
fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "blockquote"
            | "pre"
            | "hr"
            | "table"
            | "nav"
            | "section"
            | "article"
            | "div"
    )
}

struct Reader {
    list: Vec<Token>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.list.get(self.at)
    }

    /// Words and marks, up to the close of `until` (taken), or the start of a block (not taken).
    fn inlines(&mut self, until: Option<&str>) -> Vec<Inline> {
        let mut out: Vec<Inline> = Vec::new();
        while let Some(token) = self.peek() {
            match token {
                Token::Close(name) if until == Some(name.as_str()) => {
                    self.at += 1;
                    return out;
                }
                Token::Close(name) if is_block_tag(name) => return out,
                Token::Close(_) => self.at += 1,
                Token::Open(name, _) if is_block_tag(name) => return out,
                Token::Text(words) => {
                    out.push(Inline::Text(words.clone()));
                    self.at += 1;
                }
                Token::Open(name, attrs) => {
                    let (name, attrs) = (name.clone(), attrs.clone());
                    self.at += 1;
                    self.one_inline(&name, &attrs, &mut out);
                }
            }
        }
        out
    }

    fn one_inline(&mut self, name: &str, attrs: &[(String, String)], out: &mut Vec<Inline>) {
        match name {
            "strong" | "b" => out.push(Inline::Strong(self.inlines(Some("strong")))),
            "em" | "i" => out.push(Inline::Em(self.inlines(Some("em")))),
            "del" | "s" => out.push(Inline::Del(self.inlines(Some("del")))),
            "mark" => out.push(Inline::Mark(self.inlines(Some("mark")))),
            "a" => {
                let kids = self.inlines(Some("a"));
                match attr(attrs, "href") {
                    Some(href) => out.push(Inline::Link {
                        href: href.to_owned(),
                        kids,
                    }),
                    None => out.extend(kids),
                }
            }
            "code" => {
                let mut code = String::new();
                while let Some(token) = self.list.get(self.at) {
                    self.at += 1;
                    match token {
                        Token::Close(close) if close == "code" => break,
                        Token::Text(words) => code.push_str(words),
                        _ => {}
                    }
                }
                out.push(Inline::Code(code));
            }
            "span" => out.extend(self.inlines(Some("span"))),
            "img" => out.push(Inline::Image {
                src: attr(attrs, "src").unwrap_or("").to_owned(),
                alt: attr(attrs, "alt").unwrap_or("").to_owned(),
            }),
            "br" => out.push(Inline::Break),
            _ => {}
        }
    }

    /// Blocks, up to the close of `until` (taken), or the end.
    fn blocks(&mut self, until: Option<&str>) -> Vec<Block> {
        let mut out: Vec<Block> = Vec::new();
        while let Some(token) = self.peek() {
            match token {
                Token::Close(name) if until == Some(name.as_str()) => {
                    self.at += 1;
                    return out;
                }
                Token::Close(_) => self.at += 1,
                Token::Text(words) if words.trim().is_empty() => self.at += 1,
                Token::Open(name, _) if !is_block_tag(name) && name != "input" => {
                    let run = self.inlines(None);
                    if !run.is_empty() {
                        out.push(Block::Para(run));
                    }
                }
                Token::Text(_) => {
                    let run = self.inlines(None);
                    if !run.is_empty() {
                        out.push(Block::Para(run));
                    }
                }
                Token::Open(name, attrs) => {
                    let (name, attrs) = (name.clone(), attrs.clone());
                    self.at += 1;
                    self.one_block(&name, &attrs, &mut out);
                }
            }
        }
        out
    }

    fn one_block(&mut self, name: &str, attrs: &[(String, String)], out: &mut Vec<Block>) {
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name
                    .get(1..)
                    .and_then(|digit| digit.parse::<u8>().ok())
                    .unwrap_or(1);
                out.push(Block::Heading(level, self.inlines(Some(name))));
            }
            "p" => out.push(Block::Para(self.inlines(Some("p")))),
            "blockquote" => out.push(Block::Quote(self.blocks(Some("blockquote")))),
            "pre" => {
                let mut code = String::new();
                while let Some(token) = self.list.get(self.at) {
                    self.at += 1;
                    match token {
                        Token::Close(close) if close == "pre" => break,
                        Token::Text(words) => code.push_str(words),
                        _ => {}
                    }
                }
                out.push(Block::Code(code.trim_end_matches('\n').to_owned()));
            }
            "hr" => out.push(Block::Rule),
            "ul" | "ol" => out.push(self.list(name == "ol", attrs)),
            "table" => out.push(self.table()),
            // A section, an article, a nav, or a div only holds blocks.
            _ => out.extend(self.blocks(Some(name))),
        }
    }

    fn list(&mut self, ordered: bool, attrs: &[(String, String)]) -> Block {
        let start = attr(attrs, "start")
            .and_then(|digits| digits.parse::<u32>().ok())
            .unwrap_or(1);
        let close = if ordered { "ol" } else { "ul" };
        let mut items = Vec::new();
        while let Some(token) = self.peek() {
            match token {
                Token::Close(name) if name == close => {
                    self.at += 1;
                    break;
                }
                Token::Open(name, _) if name == "li" => {
                    self.at += 1;
                    items.push(self.item());
                }
                _ => self.at += 1,
            }
        }
        Block::List {
            ordered,
            start,
            items,
        }
    }

    fn item(&mut self) -> Item {
        let mut check = None;
        if let Some(Token::Open(name, attrs)) = self.peek()
            && name == "input"
            && attr(attrs, "type") == Some("checkbox")
        {
            check = Some(attr(attrs, "checked").is_some());
            self.at += 1;
        }
        let blocks = self.blocks(Some("li"));
        Item { check, blocks }
    }

    fn table(&mut self) -> Block {
        let mut head: Vec<Vec<Inline>> = Vec::new();
        let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
        let mut aligns: Vec<Align> = Vec::new();
        let mut in_head = false;
        let mut row: Vec<Vec<Inline>> = Vec::new();
        while let Some(token) = self.peek() {
            match token {
                Token::Close(name) if name == "table" => {
                    self.at += 1;
                    break;
                }
                Token::Open(name, _) if name == "thead" => {
                    in_head = true;
                    self.at += 1;
                }
                Token::Close(name) if name == "thead" => {
                    in_head = false;
                    self.at += 1;
                }
                Token::Open(name, _) if name == "tr" => {
                    row = Vec::new();
                    self.at += 1;
                }
                Token::Close(name) if name == "tr" => {
                    if in_head {
                        head = std::mem::take(&mut row);
                    } else {
                        rows.push(std::mem::take(&mut row));
                    }
                    self.at += 1;
                }
                Token::Open(name, attrs) if name == "th" || name == "td" => {
                    let style = attr(attrs, "style").unwrap_or("").to_owned();
                    let cell = name.clone();
                    self.at += 1;
                    let kids = self.inlines(Some(&cell));
                    if in_head {
                        aligns.push(if style.contains("center") {
                            Align::Center
                        } else if style.contains("right") {
                            Align::Right
                        } else {
                            Align::Left
                        });
                    }
                    row.push(kids);
                }
                _ => self.at += 1,
            }
        }
        Block::Table { head, rows, aligns }
    }
}

/// The blocks of a page made by `export::html_of`.
pub(crate) fn blocks_of(html: &str) -> Vec<Block> {
    let mut reader = Reader {
        list: tokens(html),
        at: 0,
    };
    reader.blocks(None)
}

/// The plain words of some runs, with no marks.
pub(crate) fn plain(runs: &[Inline]) -> String {
    let mut out = String::new();
    for run in runs {
        match run {
            Inline::Text(words) | Inline::Code(words) => out.push_str(words),
            Inline::Strong(kids)
            | Inline::Em(kids)
            | Inline::Del(kids)
            | Inline::Mark(kids)
            | Inline::Link { kids, .. } => out.push_str(&plain(kids)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::Break => out.push(' '),
        }
    }
    out
}

/// The plain words of some blocks, one after another.
pub(crate) fn plain_blocks(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading(_, runs) | Block::Para(runs) => out.push_str(&plain(runs)),
            Block::Quote(inner) => out.push_str(&plain_blocks(inner)),
            Block::Code(code) => out.push_str(code),
            Block::Rule => {}
            Block::List { items, .. } => {
                for item in items {
                    out.push_str(&plain_blocks(&item.blocks));
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    out.push_str(&plain(cell));
                }
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Align, Block, Inline, blocks_of, plain};
    use crate::export::html_of;

    #[test]
    fn a_page_reads_back_as_the_blocks_it_was_made_from() {
        let text = "# A heading\n\nA **bold** and *slanted* word with `code`, a [link](https://a.org/x?y=1&z=2) \
            and a note link [[id|Other]].\n\n- one\n- [x] two\n  - nested\n\n3. third\n4. fourth\n\n> quoted\n> words\n\n---\n\n```rust\nlet a = 1 < 2;\n```\n\n\
            | a | b |\n| :-- | --: |\n| 1 | 2 |\n";
        let blocks = blocks_of(&html_of(text, 1));
        assert!(matches!(&blocks[0], Block::Heading(2, kids) if plain(kids) == "A heading"));
        let Block::Para(para) = &blocks[1] else {
            panic!("{blocks:?}")
        };
        assert!(
            para.iter()
                .any(|run| matches!(run, Inline::Strong(kids) if plain(kids) == "bold"))
        );
        assert!(
            para.iter()
                .any(|run| matches!(run, Inline::Em(kids) if plain(kids) == "slanted"))
        );
        assert!(
            para.iter()
                .any(|run| matches!(run, Inline::Code(code) if code == "code"))
        );
        assert!(para.iter().any(|run| matches!(
            run,
            Inline::Link { href, .. } if href == "https://a.org/x?y=1&z=2"
        )));
        assert!(
            plain(para).contains("Other"),
            "a note link is its title: {}",
            plain(para)
        );
        let Block::List { ordered, items, .. } = &blocks[2] else {
            panic!("{blocks:?}")
        };
        assert!(!ordered);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].check, Some(true));
        assert!(
            items[1]
                .blocks
                .iter()
                .any(|block| matches!(block, Block::List { .. })),
            "nested"
        );
        let Block::List { ordered, start, .. } = &blocks[3] else {
            panic!("{blocks:?}")
        };
        assert!(*ordered && *start == 3);
        assert!(matches!(&blocks[4], Block::Quote(inner) if !inner.is_empty()));
        assert!(matches!(&blocks[5], Block::Rule));
        assert!(matches!(&blocks[6], Block::Code(code) if code == "let a = 1 < 2;"));
        let Block::Table { head, rows, aligns } = &blocks[7] else {
            panic!("{blocks:?}")
        };
        assert_eq!((head.len(), rows.len()), (2, 1));
        assert_eq!(aligns, &[Align::Left, Align::Right]);
    }

    #[test]
    fn what_is_not_a_tag_stays_words() {
        let blocks = blocks_of(&html_of("a < b and <script>x</script> & \"q\"", 0));
        let Block::Para(para) = &blocks[0] else {
            panic!("{blocks:?}")
        };
        assert_eq!(plain(para), "a < b and <script>x</script> & \"q\"");
    }
}
