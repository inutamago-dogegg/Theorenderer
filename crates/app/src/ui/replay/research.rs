use super::*;
use std::sync::OnceLock;

const WORDS: &str = "細い橋を、奥へ吸い込まれるように見せたい";
static START: OnceLock<Instant> = OnceLock::new();
static CHOSEN: OnceLock<theo_core::Item> = OnceLock::new();

#[cfg(not(test))]
pub(in crate::ui) fn live() -> bool {
    START.get().is_some()
}

#[cfg(not(test))]
pub(in crate::ui) fn begin(words: &str) {
    assert!(words == WORDS);
    static SENT: OnceLock<()> = OnceLock::new();
    SENT.set(()).expect("検索は一度だけ");
    record("検索", 1);
}

// 並行して届く画像も一行ずつ記録する。候補の中身は書かない。
pub(in crate::ui) fn record(stage: &'static str, count: usize) {
    use std::io::Write;
    let Some(start) = START.get() else { return };
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap();
    let path = PathBuf::from(env::var_os("THEORENDERER_REPLAY").unwrap()).join("metrics");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{} {stage} {count}", start.elapsed().as_millis()).unwrap();
}

fn chosen(d: &Doc) -> Option<theo_core::Item> {
    let mut items = d.editor.project().items(theo_core::Kind::Reference);
    let item = items.next()?;
    assert!(items.next().is_none());
    Some(item.clone())
}

pub(super) fn steps(steps: &mut Vec<Step>) {
    START.set(Instant::now()).unwrap();
    new_work(steps);
    steps.extend([
        AskSize(1280, 800),
        Click("AIに頼む"),
        Click("別分野の例を探す"),
        Click("Webで探す言葉"),
        Press(Key::A),
        Text(WORDS),
        Click("Codex でWeb検索"),
        Check("検索結果", |d| {
            d.state.compare.ask.research.replay_result()
        }),
    ]);
    if env::var_os("RESEARCH_PHOTO").is_some() {
        steps.push(Shot("results"));
    }
    steps.extend([
        Click("棚に入れる"),
        Check("棚に一件", |d| {
            let Some(item) = chosen(d) else { return false };
            assert!(CHOSEN.set(item).is_ok());
            record("棚", 1);
            true
        }),
        Click("「別分野の例を探す」を閉じる"),
        Press(Key::S),
        Check("保存", |d| {
            if d.state.compare.ask.open || !ready(d) || d.dirty {
                return false;
            }
            record("保存", 1);
            true
        }),
        Click("‹ 作品一覧"),
        Home,
        Click("作品1"),
        ProjectName("作品1"),
        Check("同じ資料", |d| {
            assert!(chosen(d).as_ref() == CHOSEN.get());
            record("再読込", 1);
            true
        }),
        Close,
    ]);
}
