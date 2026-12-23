//! Minimal std-only XML parser producing a small element tree.
//!
//! Supports the subset used by ddt4all/PyRen ECU databases: elements,
//! attributes (single or double quotes), text content, CDATA sections,
//! comments, processing instructions/declarations and entity references
//! (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, numeric refs). Namespaces are
//! kept literal (prefix included). Formatting whitespace text is preserved
//! in `text`; use [`Element::text_trimmed`] for leaf values.

use crate::transport::{Error, Result};

/// One XML element.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// Concatenated character data directly inside this element.
    pub text: String,
}

impl Element {
    /// Attribute value by name (first match).
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Direct child elements with this tag name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// First direct child with this tag name.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    /// First descendant (depth-first, including self) with this tag name.
    pub fn find_descendant<'a>(&'a self, name: &str) -> Option<&'a Element> {
        if self.name == name {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_descendant(name) {
                return Some(found);
            }
        }
        None
    }

    /// All descendants (depth-first, including self) with this tag name.
    pub fn find_all<'a>(&'a self, name: &'a str) -> Vec<&'a Element> {
        let mut out = Vec::new();
        if self.name == name {
            out.push(self);
        }
        for child in &self.children {
            out.extend(child.find_all(name));
        }
        out
    }

    /// Text content with surrounding whitespace removed.
    pub fn text_trimmed(&self) -> &str {
        self.text.trim()
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: &str) -> Error {
        Error::Protocol(format!("xml parse error at offset {}: {msg}", self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.bytes[self.pos..].starts_with(pat.as_bytes())
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn parse_name(&mut self) -> Result<String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected element/attribute name"));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    fn parse_attr_value(&mut self) -> Result<String> {
        let quote = self.peek().ok_or_else(|| self.err("unterminated attribute"))?;
        if quote != b'"' && quote != b'\'' {
            return Err(self.err("attribute value must be quoted"));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(self.err("unterminated attribute value")),
                Some(b) if b == quote => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'&') => {
                    self.pos += 1;
                    out.push(self.parse_entity()?);
                }
                Some(_) => {
                    let ch_len = utf8_len(self.bytes[self.pos]);
                    let end = (self.pos + ch_len).min(self.bytes.len());
                    out.push_str(&String::from_utf8_lossy(&self.bytes[self.pos..end]));
                    self.pos = end;
                }
            }
        }
    }

    fn parse_entity(&mut self) -> Result<char> {
        // `&` already consumed; read up to ';'.
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b';' {
                break;
            }
            if !(b.is_ascii_alphanumeric() || b == b'#') {
                return Err(self.err("bad entity reference"));
            }
            self.pos += 1;
        }
        if self.peek() != Some(b';') {
            return Err(self.err("unterminated entity reference"));
        }
        let ent = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
        self.pos += 1; // consume ';'
        match ent.as_str() {
            "amp" => Ok('&'),
            "lt" => Ok('<'),
            "gt" => Ok('>'),
            "quot" => Ok('"'),
            "apos" => Ok('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                let n = u32::from_str_radix(&ent[2..], 16)
                    .map_err(|_| self.err("bad numeric entity"))?;
                char::from_u32(n).ok_or_else(|| self.err("entity out of range"))
            }
            _ if ent.starts_with('#') => {
                let n: u32 = ent[1..]
                    .parse()
                    .map_err(|_| self.err("bad numeric entity"))?;
                char::from_u32(n).ok_or_else(|| self.err("entity out of range"))
            }
            _ => Err(self.err(&format!("unknown entity &{ent};"))),
        }
    }

    /// Parse character data up to the next '<', resolving entities.
    fn parse_text(&mut self, out: &mut String) -> Result<()> {
        while let Some(b) = self.peek() {
            match b {
                b'<' => return Ok(()),
                b'&' => {
                    self.pos += 1;
                    out.push(self.parse_entity()?);
                }
                _ => {
                    let ch_len = utf8_len(self.bytes[self.pos]);
                    let end = (self.pos + ch_len).min(self.bytes.len());
                    out.push_str(&String::from_utf8_lossy(&self.bytes[self.pos..end]));
                    self.pos = end;
                }
            }
        }
        Ok(())
    }

    fn expect(&mut self, pat: &str) -> Result<()> {
        if self.starts_with(pat) {
            self.pos += pat.len();
            Ok(())
        } else {
            Err(self.err(&format!("expected '{pat}'")))
        }
    }

    fn skip_until(&mut self, pat: &str) -> Result<()> {
        match find_subslice(&self.bytes[self.pos..], pat.as_bytes()) {
            Some(idx) => {
                self.pos += idx + pat.len();
                Ok(())
            }
            None => Err(self.err(&format!("unterminated sequence '{pat}'"))),
        }
    }

    fn parse_element(&mut self) -> Result<Element> {
        self.expect("<")?;
        let name = self.parse_name()?;
        let mut attrs: Vec<(String, String)> = Vec::new();
        let self_closing;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'/') => {
                    self.pos += 1;
                    self.expect(">")?;
                    self_closing = true;
                    break;
                }
                Some(b'>') => {
                    self.pos += 1;
                    self_closing = false;
                    break;
                }
                Some(_) => {
                    let key = self.parse_name()?;
                    self.skip_ws();
                    self.expect("=")?;
                    self.skip_ws();
                    let value = self.parse_attr_value()?;
                    attrs.push((key, value));
                }
                None => return Err(self.err("unterminated start tag")),
            }
        }
        let mut element = Element {
            name,
            attrs,
            children: Vec::new(),
            text: String::new(),
        };
        if self_closing {
            return Ok(element);
        }
        loop {
            if self.pos >= self.bytes.len() {
                return Err(self.err(&format!("unterminated element <{}>", element.name)));
            }
            if self.starts_with("</") {
                self.pos += 2;
                let close = self.parse_name()?;
                self.skip_ws();
                self.expect(">")?;
                if close != element.name {
                    return Err(self.err(&format!(
                        "mismatched closing tag </{close}> for <{}>",
                        element.name
                    )));
                }
                return Ok(element);
            } else if self.starts_with("<!--") {
                self.pos += 4;
                self.skip_until("-->")?;
            } else if self.starts_with("<![CDATA[") {
                self.pos += 9;
                match find_subslice(&self.bytes[self.pos..], b"]]>") {
                    Some(idx) => {
                        let raw =
                            String::from_utf8_lossy(&self.bytes[self.pos..self.pos + idx])
                                .into_owned();
                        element.text.push_str(&raw);
                        self.pos += idx + 3;
                    }
                    None => return Err(self.err("unterminated CDATA section")),
                }
            } else if self.starts_with("<?") {
                self.pos += 2;
                self.skip_until("?>")?;
            } else if self.starts_with("<!") {
                self.pos += 2;
                self.skip_until(">")?;
            } else if self.peek() == Some(b'<') {
                let child = self.parse_element()?;
                element.children.push(child);
            } else {
                let mut text = String::new();
                self.parse_text(&mut text)?;
                element.text.push_str(&text);
            }
        }
    }

    fn skip_misc(&mut self) -> Result<()> {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                self.pos += 2;
                self.skip_until("?>")?;
            } else if self.starts_with("<!--") {
                self.pos += 4;
                self.skip_until("-->")?;
            } else if self.starts_with("<!") {
                // DOCTYPE and friends: skip to '>' (no internal subset support).
                self.pos += 2;
                self.skip_until(">")?;
            } else {
                return Ok(());
            }
        }
    }
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else if first >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Parse a complete XML document and return its root element.
pub fn parse(input: &str) -> Result<Element> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_misc()?;
    let root = parser.parse_element()?;
    parser.skip_misc()?;
    if parser.pos != parser.bytes.len() {
        return Err(parser.err("trailing content after root element"));
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_elements_attrs_text_cdata_and_entities() {
        let doc = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- comment -->
<ECU name="EMS &quot;X&quot;" ver='1'>
  <Target Name="EMS3125">
    <Description><![CDATA[Motor <devri> & hiz]]></Description>
    <Empty/>
    <Item Value="42">  hello &amp; bye  </Item>
  </Target>
</ECU>"#;
        let root = parse(doc).unwrap();
        assert_eq!(root.name, "ECU");
        assert_eq!(root.attr("name"), Some("EMS \"X\""));
        assert_eq!(root.attr("ver"), Some("1"));
        let target = root.child("Target").unwrap();
        assert_eq!(target.attr("Name"), Some("EMS3125"));
        assert_eq!(
            target.child("Description").unwrap().text_trimmed(),
            "Motor <devri> & hiz"
        );
        assert!(target.child("Empty").unwrap().children.is_empty());
        assert_eq!(target.child("Item").unwrap().text_trimmed(), "hello & bye");
        assert_eq!(root.find_all("Item").len(), 1);
        assert_eq!(root.find_descendant("Description").unwrap().name, "Description");
    }

    #[test]
    fn rejects_malformed_documents() {
        assert!(parse("<A><B></A>").is_err()); // mismatched close
        assert!(parse("<A>").is_err()); // unterminated
        assert!(parse("<A x=1/>").is_err()); // unquoted attr
        assert!(parse("<A>&bogus;</A>").is_err()); // unknown entity
        assert!(parse("").is_err());
        assert!(parse("<A/><B/>").is_err()); // trailing root
        assert!(parse("< A/>").is_err());
    }

    #[test]
    fn numeric_entities_and_self_closing_children() {
        let root = parse("<R a=\"&#65;&#x42;\"><C/><C>x</C></R>").unwrap();
        assert_eq!(root.attr("a"), Some("AB"));
        assert_eq!(root.children_named("C").count(), 2);
    }
}
