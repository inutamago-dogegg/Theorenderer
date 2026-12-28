use super::*;
use image::{RgbaImage, imageops};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    ticket: Option<String>,
    base: Option<String>,
    stage: Option<Id>,
    time: Option<f64>,
    long_edge: Option<u32>,
}
pub(super) struct Picture {
    ticket: String,
    base: String,
    rx: Receiver<Result<Json>>,
    ready: Option<Result<Json>>,
}
impl Reader<'_> {
    pub(super) fn invalidate_picture(&self) {
        let mut slot = self.connection.picture.borrow_mut();
        if slot.as_ref().is_some_and(|pic| pic.base != self.base()) {
            *slot = None;
        }
    }
    pub(super) fn picture(&self, input: &Json) -> Result<Json> {
        let q: Query = serde_json::from_value(input.clone()).map_err(|_| invalid())?;
        if let Some(base) = &q.base {
            self.check(base)?;
        }
        self.invalidate_picture();
        let mut slot = self.connection.picture.borrow_mut();
        if let Some(pic) = slot.as_mut()
            && pic.ready.is_none()
        {
            match pic.rx.try_recv() {
                Ok(result) => pic.ready = Some(result),
                Err(TryRecvError::Disconnected) => pic.ready = Some(Err(Error::Disconnected)),
                Err(TryRecvError::Empty) => {}
            }
        }
        let pending = |ticket: &str| json!({"status":"準備中","ticket":ticket});
        if let Some(ticket) = q.ticket {
            if input.as_object().is_none_or(|m| m.len() != 1) {
                return Err(invalid());
            }
            let pic = slot
                .as_ref()
                .filter(|pic| pic.ticket == ticket)
                .ok_or(Error::Missing)?;
            return pic.ready.clone().unwrap_or_else(|| Ok(pending(&ticket)));
        }
        if std::sync::Arc::strong_count(&self.connection.drawing) > 1
            || slot.as_ref().is_some_and(|pic| pic.ready.is_none())
        {
            return Err(Error::Busy);
        }
        let p = self.editor.project();
        let stage = q.stage.unwrap_or_else(|| self.stage_id());
        let time = q.time.unwrap_or(p.workspace.time);
        let edge = q.long_edge.unwrap_or(1024).min(1024);
        if stage.0 != Kind::Stage
            || p.item(stage).is_err()
            || time < 0.
            || !theo_core::Time::from(time).valid()
            || edge == 0
        {
            return Err(invalid());
        }
        let whole = self.whole;
        let ids = self.selected.clone();
        if !whole && (ids.is_empty() || ids.iter().any(|&id| p.stage_of(id) != Ok(Some(stage)))) {
            return Err(problem(
                "selection",
                "舞台で見せる物を選んでください。作品全体で許すこともできます。",
            ));
        }
        let ticket = random().map_err(|_| Error::Busy)?;
        let base = self.base();
        let meta = json!({"base":base,"stage":stage,"time":time,"scope":if whole{"作品全体"}else{"選んだ物だけ"}});
        let p = p.clone();
        let (tx, rx) = mpsc::channel();
        let active = self.connection.drawing.clone();
        std::thread::Builder::new()
            .spawn(move || {
                let draw = || {
                    let renderer = render::Renderer::new()
                        .map_err(|_| problem("render", "描画を開始できません。"))?;
                    let (w, h) = p.size();
                    let rgba = if whole {
                        renderer.frame_at(&p, stage, time.into())
                    } else {
                        renderer.selected_frame(p, stage, time.into(), &ids)
                    }
                    .map_err(|_| {
                        if whole {
                            problem("render", "このコマを描けません。")
                        } else {
                            problem(
                                "selection",
                                "ほかの物と分けて描けません。作品全体で許すと絵を渡せます。",
                            )
                        }
                    })?;
                    encode(
                        RgbaImage::from_raw(w, h, rgba).ok_or(Error::Busy)?,
                        edge,
                        meta,
                    )
                };
                let result = draw();
                drop(active);
                let _ = tx.send(result);
            })
            .map_err(|_| Error::Busy)?;
        *self.last.borrow_mut() = Some(format!("最後の試写の依頼　{}", local(SystemTime::now())));
        let reply = pending(&ticket);
        *slot = Some(Picture {
            ticket,
            base,
            rx,
            ready: None,
        });
        Ok(reply)
    }
}
fn encode(source: RgbaImage, edge: u32, mut reply: Json) -> Result<Json> {
    let (w, h) = source.dimensions();
    let mut n = edge.min(w.max(h));
    loop {
        let scale = |v: u32| ((v as f64 * n as f64 / w.max(h) as f64).round() as u32).max(1);
        let (width, height) = (scale(w), scale(h));
        let resized;
        let pixels = if n == w.max(h) {
            &source
        } else {
            resized = imageops::resize(&source, width, height, imageops::FilterType::Triangle);
            &resized
        };
        let mut png = std::io::Cursor::new(Vec::new());
        pixels
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|_| Error::Busy)?;
        reply["width"] = json!(width);
        reply["height"] = json!(height);
        reply["png"] = json!(base64(png.get_ref()));
        // MCP は同じ結果を文字列と構造化データの両方で返す。
        let text = reply.to_string();
        if text.len() + json!(text).to_string().len() + 1024 < bridge::LIMIT {
            return Ok(reply);
        }
        if n == 1 {
            return Err(Error::Busy);
        }
        n = n * 3 / 4;
    }
}
fn base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = u32::from_be_bytes([
            0,
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ]);
        for i in 0..4 {
            s.push(if i > chunk.len() {
                '='
            } else {
                TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char
            });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::Edit;
    #[test]
    fn stale_and_disconnected() {
        super::super::tests::small(|r| {
            let poll = json!({"ticket":"1"});
            for change in 0..4 {
                let (tx, rx) = mpsc::channel();
                *r.connection.picture.borrow_mut() = Some(Picture {
                    ticket: "1".into(),
                    base: r.base(),
                    rx,
                    ready: None,
                });
                assert_eq!(r.picture(&poll).unwrap()["status"], "準備中");
                match change {
                    0 => r.revision += 1,
                    1 => r.selected.clear(),
                    2 => r.whole = true,
                    _ => *r.connection = Connection::default(),
                }
                let _ = tx.send(Ok(json!({"png":"古い絵"})));
                assert!(matches!(r.picture(&poll), Err(Error::Missing)));
            }
        });
    }
    #[test]
    fn same_pixels_and_transparent_selection() {
        assert_eq!(base64(b"abcd"), "YWJjZA==");
        super::super::tests::small(|r| {
            let e = &mut *r.editor;
            e.begin([8., 8.]).unwrap();
            e.finish(false);
            let renderer = render::Renderer::new().unwrap();
            let expected = renderer.frame(e.project(), 0.).unwrap();
            e.edit(Edit::Visible(false)).unwrap();
            e.edit(Edit::Add("空の層".into())).unwrap();
            let blank = renderer.frame(e.project(), 0.).unwrap();
            assert_ne!(blank, expected);
            r.selected = vec![Id(Kind::Layer, e.project().workspace.selected)];
            let fetch = |r: &Reader<'_>| {
                let ticket = r.picture(&json!({})).unwrap()["ticket"].clone();
                let result = r
                    .connection
                    .picture
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .rx
                    .recv_timeout(Duration::from_secs(60))
                    .unwrap();
                r.connection.picture.borrow_mut().as_mut().unwrap().ready = Some(result);
                r.picture(&json!({"ticket":ticket})).unwrap()
            };
            r.whole = true;
            let png = |bytes| {
                encode(RgbaImage::from_raw(16, 16, bytes).unwrap(), 1024, json!({})).unwrap()["png"]
                    .clone()
            };
            assert_eq!(fetch(r)["png"], png(blank));
            r.editor
                .manual(vec![theo_core::Op::Set(
                    Id(Kind::Layer, 2).at("visible"),
                    Value::Bool(true),
                )])
                .unwrap();
            r.whole = false;
            assert_eq!(fetch(r)["png"], png(vec![0; 16 * 16 * 4]));
        });
    }
}
