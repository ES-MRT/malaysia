use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

use bk::prelude::*;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use nix::sys::resource::{Resource, setrlimit};
use simple::pdf::Document as Pdf;
use simple::thumbnailing::declared::declared_size;
use simple::thumbnailing::sandbox::{self, INPUT, Kind};

pub const PAGE_SIZES: &str = "--page-sizes";
const PICTURE_PIXELS: u32 = 512;
const MEMORY: u64 = 1 << 30;
const PDF_HEADER: &[u8] = b"%PDF-";
const HEAD: u64 = 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub pdf: bool,
    pub sizes: Vec<(f32, f32)>,
}

pub type Pictures = State<BTreeMap<usize, Bytes>>;

pub fn page_sizes(arguments: &[String]) -> i32 {
    let _ = setrlimit(Resource::RLIMIT_AS, MEMORY, MEMORY);
    let sizes = arguments.first().and_then(|input| {
        let bytes = std::fs::read(input).ok()?;
        let pdf = Pdf::new(&bytes).ok()?;
        (0..pdf.page_count())
            .map(|index| Some(pdf.page(index)?.size()))
            .collect::<Option<Vec<_>>>()
    });
    match sizes {
        Some(sizes) => {
            for (width, height) in sizes {
                println!("{width} {height}");
            }
            0
        }
        None => 1,
    }
}

fn is_pdf(file: &Path) -> bool {
    let mut head = Vec::new();
    std::fs::File::open(file)
        .and_then(|file| file.take(HEAD).read_to_end(&mut head))
        .is_ok_and(|_| {
            head.windows(PDF_HEADER.len())
                .any(|bytes| bytes == PDF_HEADER)
        })
}

fn sizes_of(program: &Path, file: &Path) -> Option<Vec<(f32, f32)>> {
    let input = Path::new(INPUT).with_extension("pdf");
    let arguments = [PAGE_SIZES.as_ref(), input.as_os_str()];
    let told = sandbox::run(program, &arguments, file, &input)?.read("stdout")?;
    String::from_utf8(told)
        .ok()?
        .lines()
        .map(|line| {
            let (width, height) = line.split_once(' ')?;
            let size = (width.parse::<f32>().ok()?, height.parse::<f32>().ok()?);
            (size.0 > 0.0 && size.1 > 0.0).then_some(size)
        })
        .collect()
}

fn single(program: &Path, file: &Path, pixels: u32) -> Option<Vec<u8>> {
    [Kind::Picture, Kind::Svg, Kind::Text]
        .into_iter()
        .find_map(|kind| sandbox::render_file(program, file, kind, pixels))
}

pub fn first_page(file: &Path, pixels: u32) -> Option<Vec<u8>> {
    let program = std::env::current_exe().ok()?;
    match is_pdf(file) {
        true => sandbox::render_pdf_page(&program, file, 0, pixels).map(|(picture, _)| picture),
        false => single(&program, file, pixels),
    }
}

pub fn use_document(file: PathBuf) -> (State<Option<Document>>, Pictures, Callback<usize, ()>) {
    let mut document = use_state(|| None::<Document>);
    let mut pictures: Pictures = use_state(BTreeMap::new);
    let ask = use_hook(move || {
        let (ask, asked) = channel::<usize>();
        let (told, mut made) = unbounded::<(Option<Document>, Option<(usize, Vec<u8>)>)>();
        std::thread::spawn(move || {
            let Ok(program) = std::env::current_exe() else {
                return;
            };
            let pdf = is_pdf(&file);
            let sizes = pdf.then(|| sizes_of(&program, &file)).flatten();
            let picture = match pdf {
                true => None,
                false => single(&program, &file, PICTURE_PIXELS),
            };
            let size = picture.as_deref().and_then(declared_size);
            let sizes = sizes
                .or_else(|| size.map(|(width, height)| vec![(width as f32, height as f32)]))
                .unwrap_or_default();
            let first = picture.map(|picture| (0, picture));
            let _ = told.unbounded_send((Some(Document { pdf, sizes }), first));
            for index in asked.iter().filter(|_| pdf) {
                let page = u32::try_from(index).ok().and_then(|page| {
                    sandbox::render_pdf_page(&program, &file, page, PICTURE_PIXELS)
                });
                let Some((picture, _)) = page else {
                    continue;
                };
                if told.unbounded_send((None, Some((index, picture)))).is_err() {
                    return;
                }
            }
        });
        spawn(async move {
            while let Some((read, picture)) = made.next().await {
                if read.is_some() {
                    document.set(read);
                }
                if let Some((index, picture)) = picture {
                    pictures.write().insert(index, picture.into());
                }
            }
        });
        ask
    });
    let ask = Callback::new(move |index| {
        let _ = ask.send(index);
    });
    (document, pictures, ask)
}
