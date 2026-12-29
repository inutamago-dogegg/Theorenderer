use super::*;
use encoding_rs::{Encoding, SHIFT_JIS, UTF_8};
use std::{io::Read, time::Instant};

const LIMIT: usize = 8 * 1024 * 1024;

pub(super) struct Text {
    chunks: Vec<String>,
    width: f32,
    // 本文の先頭から、組版済みの各塊の下端まで。
    ends: Vec<f32>,
    #[cfg(test)]
    first: Option<usize>,
}

pub(super) fn read(shelf: &Shelf, id: &str) -> Option<Text> {
    let file = shelf.source(id).ok()?;
    let cut = file.metadata().ok()?.len() > LIMIT as u64;
    let mut bytes = Vec::new();
    file.take(LIMIT as u64).read_to_end(&mut bytes).ok()?;
    let (encoding, skip) = Encoding::for_bom(&bytes).unwrap_or_else(|| {
        let utf8 = match std::str::from_utf8(&bytes) {
            Ok(_) => true,
            Err(e) => cut && e.error_len().is_none(),
        };
        (if utf8 { UTF_8 } else { SHIFT_JIS }, 0)
    });
    let (decoded, _) = encoding.decode_without_bom_handling(&bytes[skip..]);
    let mut body = String::new();
    let mut chars = decoded.chars().peekable();
    while let Some(c) = chars.next() {
        body.push(match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                '\n'
            }
            '\n' | '\t' => c,
            c if c.is_control() => ' ',
            _ => c,
        });
    }
    if cut {
        if !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str("続きは省いています");
    }
    let mut chunks = Vec::new();
    let mut rest = body.as_str();
    while !rest.is_empty() {
        let end = rest.floor_char_boundary(2048);
        let end = if end == rest.len() {
            end
        } else {
            rest[..end].rfind('\n').map_or(end, |i| i + 1)
        };
        let (part, tail) = rest.split_at(end);
        // 次の Label が既に次の行から始まる。
        chunks.push(part.strip_suffix('\n').unwrap_or(part).to_owned());
        rest = tail;
    }
    Some(Text {
        chunks,
        width: 0.,
        ends: Vec::new(),
        #[cfg(test)]
        first: None,
    })
}

impl Text {
    pub(super) fn show(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        if self.width != width {
            self.width = width;
            self.ends.clear();
        }
        let top = ui.next_widget_position().y;
        let clip = ui.clip_rect();
        let start = self.ends.partition_point(|&y| y <= clip.top() - top);
        ui.spacing_mut().item_spacing.y = 0.;
        if start > 0 {
            ui.add_space(self.ends[start - 1]);
        }
        ui.skip_ahead_auto_ids(start);
        let mut i = start;
        let limit = self.ends.len() + 2;
        let began = Instant::now();
        while i < self.chunks.len() && ui.next_widget_position().y < clip.bottom() {
            // 終わりへ一度に送っても、一コマを長く止めずに追い付く。
            if i >= limit && began.elapsed() > Duration::from_millis(8) {
                ui.ctx().request_repaint();
                break;
            }
            ui.add(Label::new(RichText::new(&self.chunks[i]).size(15.)).wrap());
            if i == self.ends.len() {
                self.ends.push(ui.next_widget_position().y - top);
            }
            i += 1;
        }
        // まだ組んでいない分は、組んだ所の文字の詰まり方から高さを見積もる。
        let done = self.ends.len();
        if let Some(&height) = self.ends.last() {
            let bytes = |list: &[String]| list.iter().map(|s| s.len() + 1).sum::<usize>() as f32;
            let (read, rest) = self.chunks.split_at(done);
            let total = height * (1. + bytes(rest) / bytes(read));
            ui.add_space((total - (ui.next_widget_position().y - top)).max(0.));
        }
        #[cfg(test)]
        self.first.get_or_insert(self.ends.len());
    }
}

#[cfg(test)]
impl State {
    pub(in crate::ui) fn text_chunks(&self) -> (usize, usize) {
        let text = self
            .reading
            .as_ref()
            .unwrap()
            .content
            .text
            .as_ref()
            .unwrap();
        (text.first.unwrap(), text.chunks.len())
    }
}
