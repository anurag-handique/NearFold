//! A small layer over quick-xml with the limits that hostile files need.

use crate::guard::{Guard, Result};
use crate::types::Reason;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::io::{self, BufRead, BufReader, Read};

/// One tag or one run of text has to fit in memory. Excel allows 32,767 characters in a cell.
const MAX_NODE: usize = 8 << 20;
/// Real Office files nest a few dozen levels deep.
const MAX_DEPTH: usize = 1000;

pub struct Xml<'a> {
    reader: Reader<Bounded<'a>>,
    guard: &'a Guard<'a>,
    buffer: Vec<u8>,
    depth: usize,
}

pub enum Node {
    Open(Tag),
    /// The name without its prefix.
    Close(String),
    Text(String),
    End,
}

pub struct Tag(BytesStart<'static>);

impl Tag {
    /// The name without its prefix. Office uses fixed prefixes, but other programs may not.
    pub fn name(&self) -> &str {
        local(self.0.name().into_inner())
    }

    /// The first attribute with this name, whatever its prefix.
    pub fn get(&self, name: &str) -> Option<String> {
        self.find(|key| local(key) == name)
    }

    /// The `r:id` of a relationship. Plain `id` often stands next to it and means something else.
    pub fn relation(&self) -> Option<String> {
        self.find(|key| key.contains(':') && local(key) == "id")
    }

    /// True unless the value says no: `<w:b/>` and `w:val="1"` both mean yes.
    pub fn is_on(&self, name: &str) -> bool {
        !matches!(self.get(name).as_deref(), Some("0" | "false" | "off"))
    }

    fn find(&self, wanted: impl Fn(&str) -> bool) -> Option<String> {
        // Without the check for repeated names, which compares every pair.
        let mut attributes = self.0.attributes();
        attributes
            .with_checks(false)
            .flatten()
            .find(|attribute| wanted(attribute.key.into_inner()))
            .and_then(|attribute| {
                let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
                Some(value.into_owned())
            })
    }
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

impl<'a> Xml<'a> {
    pub fn new(input: Box<dyn Read + 'a>, guard: &'a Guard<'a>) -> Self {
        let mut reader = Reader::from_reader(Bounded {
            inner: BufReader::with_capacity(32 << 10, input),
            left: MAX_NODE,
        });
        reader.config_mut().expand_empty_elements = true;
        Self {
            reader,
            guard,
            buffer: Vec::new(),
            depth: 0,
        }
    }

    pub fn next(&mut self) -> Result<Node> {
        loop {
            self.buffer.clear();
            self.reader.get_mut().left = MAX_NODE;
            let event = match self.reader.read_event_into(&mut self.buffer) {
                Ok(event) => event,
                Err(_) => return Err(self.guard.explain(Reason::Damaged)),
            };
            match event {
                Event::Start(tag) => {
                    self.depth += 1;
                    if self.depth > MAX_DEPTH {
                        return Err(Reason::Hostile.into());
                    }
                    return Ok(Node::Open(Tag(tag.into_owned())));
                }
                Event::End(tag) => {
                    self.depth = self.depth.saturating_sub(1);
                    let name = local(tag.name().into_inner()).to_owned();
                    return Ok(Node::Close(name));
                }
                Event::Text(text) => return Ok(Node::Text(text.into_inner().into_owned())),
                Event::CData(text) => return Ok(Node::Text(text.into_inner().into_owned())),
                Event::GeneralRef(entity) => {
                    let character = match &*entity {
                        "lt" => '<',
                        "gt" => '>',
                        "amp" => '&',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => match entity.resolve_char_ref() {
                            Ok(Some(character)) => character,
                            _ => return Err(Reason::Damaged.into()),
                        },
                    };
                    return Ok(Node::Text(String::from(character)));
                }
                // Office files never have one, and it is where entity attacks live.
                Event::DocType(_) => return Err(Reason::Hostile.into()),
                Event::Eof if self.depth > 0 => return Err(Reason::Damaged.into()),
                Event::Eof => return Ok(Node::End),
                Event::Empty(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            }
        }
    }

    /// Skips the rest of the element whose `Open` was just returned.
    pub fn skip(&mut self) -> Result<()> {
        let outside = self.depth.saturating_sub(1);
        while self.depth > outside {
            if matches!(self.next()?, Node::End) {
                break;
            }
        }
        Ok(())
    }

    /// Collects the text up to the end of the element whose `Open` was just returned.
    pub fn text(&mut self) -> Result<String> {
        let outside = self.depth.saturating_sub(1);
        let mut all = String::new();
        while self.depth > outside {
            match self.next()? {
                Node::Text(text) if all.len() < MAX_NODE => all.push_str(&text),
                Node::Text(_) => return Err(Reason::Hostile.into()),
                Node::End => break,
                Node::Open(_) | Node::Close(_) => {}
            }
        }
        Ok(all)
    }
}

/// Stops when one node grows too large.
struct Bounded<'a> {
    inner: BufReader<Box<dyn Read + 'a>>,
    left: usize,
}

impl Read for Bounded<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.inner.read(out)
    }
}

impl BufRead for Bounded<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.left == 0 {
            return Err(io::Error::other("node too large"));
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, count: usize) {
        self.left = self.left.saturating_sub(count);
        self.inner.consume(count);
    }
}
