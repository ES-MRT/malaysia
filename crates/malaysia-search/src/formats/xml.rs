use quick_xml::Reader;
use quick_xml::events::Event;

use super::markup::{entity, html};
use super::zip::Archive;
use super::{Format, Sink, decode};

const MAX_DEPTH: usize = 256;
const MAX_PARTS: usize = 2_000;

struct Rules<'a> {
    kept: &'a [&'a [u8]],
    breaks: &'a [&'a [u8]],
    spaces: &'a [&'a [u8]],
}

const WORD: Rules = Rules {
    kept: &[b"t"],
    breaks: &[b"p"],
    spaces: &[b"tab", b"br"],
};
const SHARED_STRINGS: Rules = Rules {
    kept: &[b"t"],
    breaks: &[b"si"],
    spaces: &[],
};
const SLIDE: Rules = Rules {
    kept: &[b"t"],
    breaks: &[b"p"],
    spaces: &[b"br"],
};
const OPEN_DOCUMENT: Rules = Rules {
    kept: &[b"body"],
    breaks: &[b"p", b"h", b"table-row"],
    spaces: &[b"s", b"tab", b"line-break", b"table-cell"],
};

fn local(name: &[u8]) -> &[u8] {
    name.rsplit(|&byte| byte == b':').next().unwrap_or(name)
}

fn text(xml: &[u8], rules: &Rules, sink: &mut Sink) {
    let mut reader = Reader::from_reader(xml);
    let (mut depth, mut kept) = (0usize, 0usize);
    while !sink.full() {
        let Ok(event) = reader.read_event() else {
            return;
        };
        match event {
            Event::Start(start) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return;
                }
                let name = local(start.name().0);
                kept += usize::from(rules.kept.contains(&name));
                if rules.spaces.contains(&name) {
                    sink.separate(' ');
                }
            }
            Event::Empty(empty) if rules.spaces.contains(&local(empty.name().0)) => {
                sink.separate(' ')
            }
            Event::End(end) => {
                depth = depth.saturating_sub(1);
                let name = local(end.name().0);
                kept -= usize::from(rules.kept.contains(&name) && kept > 0);
                if rules.breaks.contains(&name) {
                    sink.separate('\n');
                }
            }
            Event::Text(run) if kept > 0 => {
                if let Ok(run) = run.decode() {
                    sink.push_str(&run);
                }
            }
            Event::CData(run) if kept > 0 => sink.push_str(&String::from_utf8_lossy(&run)),
            Event::GeneralRef(reference) if kept > 0 => {
                if let Some(c) = reference.decode().ok().and_then(|name| entity(&name)) {
                    sink.push(c);
                }
            }
            Event::Eof => return,
            _ => {}
        }
    }
}

fn numbered(archive: &Archive, prefix: &[u8]) -> Vec<Vec<u8>> {
    let mut parts: Vec<(u64, Vec<u8>)> = archive
        .names()
        .filter_map(|name| {
            let number = name.strip_prefix(prefix)?.strip_suffix(b".xml")?;
            let number = std::str::from_utf8(number).ok()?.parse().ok()?;
            Some((number, name.to_vec()))
        })
        .take(MAX_PARTS)
        .collect();
    parts.sort();
    parts.into_iter().map(|(_, name)| name).collect()
}

fn attribute(xml: &[u8], element: &[u8], key: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut reader = Reader::from_reader(xml);
    let mut found = Vec::new();
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(start) | Event::Empty(start) if local(start.name().0) == element => {
                let get = |wanted: &[u8]| {
                    start
                        .attributes()
                        .flatten()
                        .find(|attribute| local(attribute.key.0) == wanted)
                        .map(|attribute| attribute.value.to_vec())
                };
                if let Some(value) = get(key) {
                    found.push((get(b"id").unwrap_or_default(), value));
                }
                if found.len() >= MAX_PARTS {
                    break;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    found
}

fn epub(archive: &Archive, sink: &mut Sink) {
    let Some(container) = archive.read(b"META-INF/container.xml") else {
        return;
    };
    let Some((_, opf)) = attribute(&container, b"rootfile", b"full-path")
        .into_iter()
        .next()
    else {
        return;
    };
    let Some(package) = archive.read(&opf) else {
        return;
    };
    let folder = opf
        .iter()
        .rposition(|&byte| byte == b'/')
        .map_or(&opf[..0], |slash| &opf[..=slash]);
    let manifest = attribute(&package, b"item", b"href");
    for (_, idref) in attribute(&package, b"itemref", b"idref") {
        let Some((_, href)) = manifest.iter().find(|(id, _)| *id == idref) else {
            continue;
        };
        if let Some(chapter) = archive.read(&[folder, href].concat()) {
            html(&decode(&chapter), sink);
            sink.separate('\n');
        }
        if sink.full() {
            return;
        }
    }
}

pub fn package(format: Format, archive: &Archive, sink: &mut Sink) {
    let mut part = |name: &[u8], rules: &Rules| {
        if let Some(xml) = archive.read(name) {
            text(&xml, rules, sink);
            sink.separate('\n');
        }
    };
    match format {
        Format::Docx => part(b"word/document.xml", &WORD),
        Format::Xlsx => part(b"xl/sharedStrings.xml", &SHARED_STRINGS),
        Format::Pptx => {
            for slide in numbered(archive, b"ppt/slides/slide") {
                part(&slide, &SLIDE);
            }
        }
        Format::OpenDocument => part(b"content.xml", &OPEN_DOCUMENT),
        Format::Epub => epub(archive, sink),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::zip::tests::archive;
    use super::super::{Format, extract};

    #[test]
    fn office_packages_give_their_text_in_order() {
        let docx = archive(&[(
            "word/document.xml",
            br#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Hola</w:t></w:r><w:r><w:t xml:space="preserve"> mundo &amp; m&#225;s</w:t></w:r></w:p><w:p><w:r><w:instrText>HIDDEN</w:instrText><w:t>Dos</w:t></w:r></w:p></w:body></w:document>"#,
        )]);
        assert_eq!(extract(Format::Docx, &docx), "Hola mundo & más\nDos\n");
        let xlsx = archive(&[(
            "xl/sharedStrings.xml",
            br#"<sst><si><t>Total</t></si><si><r><t>Ene</t></r><r><t>ro</t></r></si></sst>"#,
        )]);
        assert_eq!(extract(Format::Xlsx, &xlsx), "Total\nEnero\n");
        let pptx = archive(&[
            (
                "ppt/slides/slide10.xml",
                b"<p:sld><a:p><a:t>Ten</a:t></a:p></p:sld>",
            ),
            (
                "ppt/slides/slide2.xml",
                b"<p:sld><a:p><a:t>Two</a:t></a:p></p:sld>",
            ),
        ]);
        assert_eq!(extract(Format::Pptx, &pptx), "Two\nTen\n");
        let odt = archive(&[(
            "content.xml",
            br#"<office:document-content><office:automatic-styles><style:style style:name="P1"/></office:automatic-styles><office:body><office:text><text:h>Title</text:h><text:p>a<text:s/>b<text:tab/>c</text:p></office:text></office:body></office:document-content>"#,
        )]);
        assert_eq!(extract(Format::OpenDocument, &odt), "Title\na b c\n");
        let epub = archive(&[
            ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#),
            ("OPS/book.opf", br#"<package><manifest><item id="c2" href="two.xhtml"/><item id="c1" href="one.xhtml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#),
            ("OPS/one.xhtml", b"<html><body><p>First</p></body></html>"),
            ("OPS/two.xhtml", b"<html><body><p>Second</p></body></html>"),
        ]);
        assert_eq!(extract(Format::Epub, &epub), "First\nSecond\n");
    }

    #[test]
    fn malformed_or_deeply_nested_packages_stop_without_failing() {
        let deep = format!(
            "<w:document><w:body>{}<w:t>lost</w:t></w:body></w:document>",
            "<w:p>".repeat(100_000)
        );
        let docx = archive(&[("word/document.xml", deep.as_bytes())]);
        assert_eq!(extract(Format::Docx, &docx), "");
        let broken = archive(&[("word/document.xml", b"<w:p><w:t>kept</w:t></w:q><w:t>after")]);
        assert_eq!(extract(Format::Docx, &broken), "kept\n");
        assert_eq!(extract(Format::Epub, b"PK\x03\x04garbage"), "");
    }
}
