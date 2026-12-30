//! 名前を引いた結果を全件調べ、接続先を固定する。転送も一件ずつ扱う。
use super::host;
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{net::IpAddr, time::Instant};
const HTML: usize = 1024 * 1024;
const IMAGE: usize = 5 * 1024 * 1024;
const HEADER: usize = 32768;

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !matches!(
            v.octets(),
            [0 | 10 | 127, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
                | [224..=255, ..]
        ),
        IpAddr::V6(v) => {
            matches!(v.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    v.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, ..]
                )
        }
    }
}
fn absolute(base: &str, target: &str) -> Option<String> {
    let origin = format!("https://{}", host(base)?);
    let path = base.split(['?', '#']).next()?;
    let url = if target.starts_with("https://") {
        target.into()
    } else if let Some(rest) = target.strip_prefix("http://") {
        // 絵の場所だけ古い書き方のページが多い。通信は常にhttpsで行う。
        format!("https://{rest}")
    } else if target.starts_with("//") {
        format!("https:{target}")
    } else if target.starts_with('/') {
        format!("{origin}{target}")
    } else if target.is_empty() || target.contains(':') || target.starts_with(['?', '#']) {
        return None;
    } else if path == origin {
        format!("{origin}/{target}")
    } else {
        format!("{}/{target}", path.rsplit_once('/')?.0)
    };
    host(&url)?;
    Some(url)
}
fn picture(html: &str) -> Option<String> {
    // 本文やスクリプトに書かれた例示用のタグを取り込まない。
    let lower = html.to_ascii_lowercase();
    let mut rest = html;
    while let Some((_, tag)) = rest.split_once('<') {
        if let Some(c) = tag.strip_prefix("!--") {
            rest = c.split_once("-->")?.1;
            continue;
        }
        let (tag, tail) = tag.split_once('>')?;
        rest = tail;
        let (name, mut attrs) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        match name.to_ascii_lowercase().as_str() {
            "/head" | "body" => break,
            kind @ ("script" | "style" | "title" | "textarea" | "template" | "noscript") => {
                let start = html.len() - rest.len();
                let end = lower[start..].find(&format!("</{kind}>"))?;
                rest = &html[start + end + kind.len() + 3..];
                continue;
            }
            _ => {}
        }
        let key_name = if name.eq_ignore_ascii_case("meta") {
            "content"
        } else if name.eq_ignore_ascii_case("link") {
            "href"
        } else {
            continue;
        };
        let mut image = false;
        let mut value = None;
        while let Some((key, after)) = attrs.trim_start().split_once('=') {
            let after = after.trim_start();
            let v;
            match after.chars().next()? {
                q @ ('\'' | '"') => (v, attrs) = after[1..].split_once(q)?,
                _ => (v, attrs) = after.split_once(char::is_whitespace).unwrap_or((after, "")),
            }
            match key.trim().to_ascii_lowercase().as_str() {
                "property" | "name" => {
                    image = matches!(
                        v.to_ascii_lowercase().as_str(),
                        "og:image"
                            | "og:image:url"
                            | "og:image:secure_url"
                            | "twitter:image"
                            | "twitter:image:src"
                    )
                }
                "itemprop" => image |= v.eq_ignore_ascii_case("image"),
                "rel" => image = v.eq_ignore_ascii_case("image_src"),
                k if k == key_name => value = Some(v),
                _ => {}
            }
        }
        if image && let Some(v) = value {
            return Some(v.trim().replace("&amp;", "&"));
        }
    }
    None
}
/// 紹介用の指定がないページでは、本文の絵を上から順に試す。印や飾りの絵は名前で外す。
fn body_pictures(html: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    let lower = html.to_ascii_lowercase();
    let mut at = lower.find("<body").unwrap_or(0);
    while let Some(i) = lower[at..].find('<') {
        at += i;
        if let Some(kind) = ["script", "style", "template", "header", "nav", "footer"]
            .into_iter()
            .find(|k| {
                lower[at + 1..].starts_with(k)
                    && lower[at + 1 + k.len()..].starts_with([' ', '>', '\n', '\t', '\r'])
            })
        {
            let Some(end) = lower[at..].find(&format!("</{kind}")) else {
                break;
            };
            at += end + 2;
            continue;
        }
        let Some(len) = lower[at..].find('>') else {
            break;
        };
        let tag = &html[at..at + len];
        at += len;
        if !lower[at - len..].starts_with("<img") {
            continue;
        }
        let value = |key: &str| {
            let tag_lower = tag.to_ascii_lowercase();
            let start = [' ', '\n', '\t', '\r']
                .into_iter()
                .find_map(|c| tag_lower.find(&format!("{c}{key}=")))?
                + key.len()
                + 2;
            let rest = &tag[start..];
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
            Some(match quote {
                Some(q) => rest[1..].split(q).next()?,
                None => rest.split_whitespace().next()?,
            })
        };
        let Some(src) = value("data-src")
            .or_else(|| value("src"))
            .map(|v| v.trim().replace("&amp;", "&"))
        else {
            continue;
        };
        let name = src.to_ascii_lowercase();
        if name.is_empty()
            || name.starts_with("data:")
            || ["logo", "icon", "sprite", "avatar", "blank", ".svg", ".gif"]
                .iter()
                .any(|w| name.contains(w))
            || found.contains(&src)
        {
            continue;
        }
        found.push(src);
        if found.len() == 3 {
            break;
        }
    }
    found
}
trait Transport {
    fn lookup(&self, site: &str, until: Instant) -> Option<Vec<IpAddr>>;
    fn request(&self, url: &str, ip: IpAddr, max: usize, until: Instant) -> Option<Vec<u8>>;
}
#[cfg(not(test))]
struct Curl;
#[cfg(not(test))]
impl Transport for Curl {
    fn lookup(&self, site: &str, until: Instant) -> Option<Vec<IpAddr>> {
        use std::net::ToSocketAddrs;
        let name = format!("{site}.");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .spawn(move || {
                let result = (name.as_str(), 443)
                    .to_socket_addrs()
                    .ok()
                    .map(|a| a.map(|s| s.ip()).collect());
                let _ = tx.send(result);
            })
            .ok()?;
        rx.recv_timeout(until.checked_duration_since(Instant::now())?)
            .ok()?
    }
    fn request(&self, url: &str, ip: IpAddr, max: usize, until: Instant) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut child = curl_command(url, ip, max, until)?.spawn().ok()?;
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()?
            .take((max + HEADER + 1) as u64)
            .read_to_end(&mut bytes);
        if read.is_err() || bytes.len() > max + HEADER {
            let _ = child.kill();
        }
        let ok = child.wait().ok()?.success();
        // ページは先頭だけで足りる。長くても、読めた所までを渡す。
        let cut = max == HTML && bytes.len() > max;
        (read.is_ok() && (cut || ok && bytes.len() <= max + HEADER)).then_some(bytes)
    }
}
fn curl_command(
    url: &str,
    ip: IpAddr,
    max: usize,
    until: Instant,
) -> Option<std::process::Command> {
    use std::process::{Command, Stdio};
    let site = host(url)?;
    let addr = match ip {
        IpAddr::V4(v) => v.to_string(),
        IpAddr::V6(v) => format!("[{v}]"),
    };
    let seconds = until
        .checked_duration_since(Instant::now())?
        .as_secs()
        .min(5);
    if seconds == 0 {
        return None;
    }
    #[cfg(windows)]
    let root = std::env::var_os("SystemRoot")?;
    #[cfg(windows)]
    let mut cmd = Command::new(std::path::Path::new(&root).join("System32/curl.exe"));
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    // get_envs には親からの継承分が出ないため、試験では消す対象を明示する。
    #[cfg(test)]
    cmd.env("HTTPS_PROXY", "proxy.invalid")
        .env("CURL_HOME", "unused");
    cmd.env_clear();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000).env("SystemRoot", root);
    }
    cmd.args([
        "-q",
        "--user-agent",
        "Mozilla/5.0 (compatible; Theorenderer)",
        "--silent",
        "--globoff",
        "--proto",
        "=https",
        "--noproxy",
        "*",
        "--http1.1",
        "--include",
        "--max-time",
        &seconds.to_string(),
        "--resolve",
        &format!("{site}:443:{addr}"),
        "--url",
        url,
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .stdout(Stdio::piped());
    if max != HTML {
        cmd.args(["--max-filesize", &max.to_string()]);
    }
    Some(cmd)
}

fn page_site(site: &str) -> &str {
    match site.split_once('.') {
        Some((prefix, rest)) if prefix.eq_ignore_ascii_case("www") => rest,
        _ => site,
    }
}

fn fetch(
    t: &impl Transport,
    mut url: String,
    max: usize,
    until: Instant,
) -> Option<(String, String, Vec<u8>)> {
    for _ in 0..=3 {
        let site = host(&url)?;
        if Instant::now() >= until {
            return None;
        }
        let ips = t.lookup(site, until)?;
        if !ips.iter().copied().all(public) {
            return None;
        }
        // IPv6の道がない回線でも届くように、IPv4から試す。
        let raw = ips
            .iter()
            .filter(|ip| ip.is_ipv4())
            .chain(ips.iter().filter(|ip| ip.is_ipv6()))
            .take(2)
            .find_map(|&ip| t.request(&url, ip, max, until))?;
        let end = raw.windows(4).position(|s| s == b"\r\n\r\n")?;
        if end > HEADER || (max != HTML && raw.len() - end - 4 > max) {
            return None;
        }
        let mut lines = std::str::from_utf8(&raw[..end]).ok()?.lines();
        let status = lines.next()?.split_whitespace().nth(1)?;
        let header = |key: &str| {
            lines.clone().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case(key).then(|| v.trim())
            })
        };
        if matches!(status, "301" | "302" | "303" | "307" | "308") {
            let next = absolute(&url, header("location")?)?;
            if max == HTML && !page_site(host(&next)?).eq_ignore_ascii_case(page_site(site)) {
                return None;
            }
            url = next;
            continue;
        }
        if status != "200" {
            return None;
        }
        let mime = header("content-type")?
            .split(';')
            .next()?
            .trim()
            .to_ascii_lowercase();
        let body = &raw[end + 4..];
        return Some((url, mime, body[..body.len().min(max)].to_vec()));
    }
    None
}
fn decode(mime: &str, bytes: &[u8]) -> Option<RgbaImage> {
    let format = match mime {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::WebP,
        _ => return None,
    };
    if image::guess_format(bytes).ok()? != format {
        return None;
    }
    let reader = || {
        let mut r = ImageReader::with_format(std::io::Cursor::new(bytes), format);
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(64 * 1024 * 1024);
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        r.limits(limits);
        r
    };
    let (w, h) = reader().into_dimensions().ok()?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 12_000_000 {
        return None;
    }
    Some(reader().decode().ok()?.thumbnail(640, 400).into_rgba8())
}
fn load(t: &impl Transport, url: &str, until: Instant) -> Option<RgbaImage> {
    let missing = |reason: &'static str| {
        #[cfg(feature = "replay")]
        crate::ui::replay::research::record(
            if Instant::now() >= until {
                "期限"
            } else {
                reason
            },
            1,
        );
        #[cfg(not(feature = "replay"))]
        let _ = reason;
        None
    };
    let Some((page, mime, html)) = fetch(t, url.into(), HTML, until) else {
        return missing("ページ取得");
    };
    if mime != "text/html" {
        return missing("ページ形式");
    }
    let html = String::from_utf8_lossy(&html);
    let Some(target) = picture(&html) else {
        // 小さな飾りを作品の絵として見せない。
        return body_pictures(&html)
            .iter()
            .find_map(|target| {
                let (_, mime, bytes) = fetch(t, absolute(&page, target)?, IMAGE, until)?;
                decode(&mime, &bytes).filter(|im| im.width() >= 300 && im.height() >= 150)
            })
            .or_else(|| missing("画像指定なし"));
    };
    let Some(url) = absolute(&page, &target) else {
        return missing("画像URL");
    };
    let Some((_, mime, bytes)) = fetch(t, url, IMAGE, until) else {
        return missing("画像取得");
    };
    decode(&mime, &bytes).or_else(|| missing("画像形式"))
}
pub(super) fn get(url: &str, until: Instant) -> Option<RgbaImage> {
    #[cfg(all(feature = "replay", not(test)))]
    if !crate::ui::replay::research::live() {
        return None;
    }
    #[cfg(not(test))]
    let transport = Curl;
    #[cfg(test)]
    let transport = Fake;
    load(&transport, url, until)
}

#[cfg(test)]
struct Fake;
#[cfg(test)]
impl Transport for Fake {
    fn lookup(&self, site: &str, _: Instant) -> Option<Vec<IpAddr>> {
        let mut ips = vec!["8.8.8.8".parse().unwrap()];
        if site == "private.example" {
            ips.push("10.0.0.1".parse().unwrap())
        }
        Some(ips)
    }
    fn request(&self, url: &str, ip: IpAddr, _: usize, _: Instant) -> Option<Vec<u8>> {
        assert_eq!(ip.to_string(), "8.8.8.8");
        assert_ne!(host(url), Some("private.example"));
        let mut response = b"HTTP/1.1 200 OK\r\nContent-Type: ".to_vec();
        match url {
            "https://studio.example/big.png" => {
                response.extend_from_slice(b"image/png\r\n\r\n");
                response.resize(response.len() + IMAGE + 1, 0);
            }
            "https://studio.example/arch" => {
                return Some(
                    b"HTTP/1.1 302 Found\r\nLocation: https://www.studio.example/arch\r\n\r\n"
                        .to_vec(),
                );
            }
            "https://www.studio.example/back" => {
                return Some(
                    b"HTTP/1.1 302 Found\r\nLocation: https://studio.example/plain\r\n\r\n"
                        .to_vec(),
                );
            }
            "https://studio.example/other" => {
                return Some(
                    b"HTTP/1.1 302 Found\r\nLocation: https://images.studio.example/arch\r\n\r\n"
                        .to_vec(),
                );
            }
            "https://www.private.example/back" => {
                return Some(
                    b"HTTP/1.1 302 Found\r\nLocation: https://private.example/arch\r\n\r\n"
                        .to_vec(),
                );
            }
            "https://www.studio.example/arch" | "https://studio.example/plain" => {
                response.extend_from_slice(b"text/html; charset=utf-8\r\n\r\n");
                response.extend_from_slice(
                    br#"<META content='//cdn.example/art.png' property="og:image">"#,
                );
            }
            "https://cdn.example/art.png" => {
                response.extend_from_slice(b"image/png\r\n\r\n");
                let pixels = image::RgbaImage::from_fn(320, 160, |x, y| {
                    let edge = x.abs_diff(160);
                    let depth = y.saturating_sub(15 + edge / 3);
                    image::Rgba(if depth == 0 {
                        [94, 140, 157, 255]
                    } else if (x + depth / 2) % 32 < 6 {
                        [255, 223, 147, 255]
                    } else {
                        [30, 43, 66, 255]
                    })
                });
                let mut out = std::io::Cursor::new(Vec::new());
                pixels.write_to(&mut out, ImageFormat::Png).ok()?;
                response.extend(out.into_inner());
            }
            "https://studio.example/redirect" => {
                return Some(
                    b"HTTP/1.1 302 Found\r\nLocation: https://private.example/image\r\n\r\n"
                        .to_vec(),
                );
            }
            "https://studio.example/loop" => {
                return Some(b"HTTP/1.1 302 Found\r\nLocation: /loop\r\n\r\n".to_vec());
            }
            "https://studio.example/large" => {
                response.extend_from_slice(b"text/html\r\n\r\n");
                response.extend_from_slice(
                    br#"<link rel="image_src" href="http://cdn.example/art.png">"#,
                );
                response.resize(response.len() + HTML + 1, b' ');
            }
            "https://studio.example/museum" => response.extend_from_slice(
                b"text/html\r\n\r\n<head></head><body><img src='https://cdn.example/art.png'>",
            ),
            _ => response.extend_from_slice(b"text/html\r\n\r\n<head></head>"),
        }
        Some(response)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn deadline() -> Instant {
        Instant::now() + std::time::Duration::from_secs(10)
    }
    #[test]
    fn preview_command_passes_only_the_required_system_environment() {
        let cmd = curl_command(
            "https://studio.example/arch",
            "8.8.8.8".parse().unwrap(),
            HTML,
            deadline(),
        )
        .unwrap();
        #[cfg(windows)]
        {
            let root = std::env::var_os("SystemRoot").unwrap();
            assert_eq!(
                cmd.get_program(),
                std::path::Path::new(&root)
                    .join("System32/curl.exe")
                    .as_os_str()
            );
            assert!(
                cmd.get_envs()
                    .eq([(std::ffi::OsStr::new("SystemRoot"), Some(root.as_os_str()))])
            );
        }
        #[cfg(not(windows))]
        assert_eq!(cmd.get_envs().count(), 0);
        let args = cmd.get_args().collect::<Vec<_>>();
        assert_eq!(args[0], "-q");
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "--noproxy" && pair[1] == "*")
        );
    }

    #[test]
    fn official_page_accepts_www_in_both_directions_and_rechecks_addresses() {
        for url in [
            "https://studio.example/arch",
            "https://www.studio.example/back",
        ] {
            assert!(load(&Fake, url, deadline()).is_some(), "{url}");
        }
        for url in [
            "https://studio.example/other",
            "https://www.private.example/back",
        ] {
            assert!(
                fetch(&Fake, url.into(), HTML, deadline()).is_none(),
                "{url}"
            );
        }
    }

    #[test]
    fn local_and_reserved_destinations_are_never_contacted() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.1.0.1",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.1.1",
            "100.64.1.1",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "2002:7f00:1::",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        for url in [
            "http://studio.example/a",
            "https://127.0.0.1/a",
            "https://[::1]/",
            "https://name@studio.example/a",
            "https://private.example/a",
        ] {
            assert!(
                fetch(&Fake, url.into(), HTML, deadline()).is_none(),
                "{url}"
            );
        }
    }
    #[test]
    fn image_redirect_checks_every_dns_answer() {
        assert!(
            fetch(
                &Fake,
                "https://studio.example/redirect".into(),
                IMAGE,
                deadline()
            )
            .is_none()
        );
    }
    #[test]
    fn redirects_stop_even_on_a_public_loop() {
        assert!(
            fetch(
                &Fake,
                "https://studio.example/loop".into(),
                HTML,
                deadline()
            )
            .is_none()
        );
    }
    #[test]
    fn expired_search_skips_download() {
        assert!(load(&Fake, "https://studio.example/arch", Instant::now()).is_none());
    }
    #[test]
    fn body_and_script_examples_do_not_trigger_image_downloads() {
        assert!(picture("<script>let t=\"<meta property='og:image' content='/art.png'>\"</script><body><meta property='og:image' content='/other.png'>").is_none());
    }
    #[test]
    fn page_without_a_named_picture_offers_the_ones_in_its_body() {
        assert_eq!(
            body_pictures(
                r#"<head></head><body><header><img src="/top.png"></header><img src="/logo.png">
                <script>"<img src='/code.png'>"</script><IMG class=a data-src='/work.jpg?a=1&amp;b=2' src="data:x">
                <img
                src=/second.jpg alt="夜"><img src="/work.jpg?a=1&amp;b=2"></body>"#
            ),
            ["/work.jpg?a=1&b=2", "/second.jpg"]
        );
        assert!(load(&Fake, "https://studio.example/museum", deadline()).is_some());
    }
    #[test]
    fn oversized_image_is_rejected() {
        assert!(
            fetch(
                &Fake,
                "https://studio.example/big.png".into(),
                IMAGE,
                deadline()
            )
            .is_none()
        );
    }
    #[test]
    fn long_page_shows_the_picture_named_at_its_head() {
        let url = "https://studio.example/large";
        let (_, _, page) = fetch(&Fake, url.into(), HTML, deadline()).unwrap();
        assert_eq!(page.len(), HTML);
        assert!(load(&Fake, url, deadline()).is_some());
    }
    #[test]
    fn only_images_with_matching_type_are_shown() {
        let (_, _, bytes) = fetch(
            &Fake,
            "https://cdn.example/art.png".into(),
            IMAGE,
            deadline(),
        )
        .unwrap();
        assert!(decode("text/html", &bytes).is_none());
        assert!(decode("image/jpeg", &bytes).is_none());
        assert!(decode("image/png", b"<html>").is_none());
        assert!(decode("image/png", &bytes[..12]).is_none());
    }
    #[test]
    fn compressed_image_with_too_many_pixels_is_rejected() {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 4000, 3100);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_color(png::ColorType::Grayscale);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![0; 500 * 3100])
            .unwrap();
        assert!(bytes.len() < IMAGE);
        assert!(decode("image/png", &bytes).is_none());
    }
}
