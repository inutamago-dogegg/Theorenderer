//! 絵を描きながら資料の曲を聴く。時刻と範囲は曲の標本フレーム単位、終端は含まない。
mod mp4;
mod playback;
mod read;
mod wave;
pub use playback::{Command, Player, Status};
use std::{io, time::Duration};
pub use wave::{Peak, Waveform};

/// 機器を開かずに、聴ける曲と外部で聴く資料を区別する。
pub fn inspect(path: &std::path::Path) -> Result<Info, Error> {
    std::panic::catch_unwind(|| read::Reader::open(path).map(|r| r.info))
        .unwrap_or(Err(Error::Corrupt))
}

/// 棚が開いた原本から、写しを作る前に一覧用の長さを読む。
pub fn inspect_file(file: std::fs::File) -> Result<Info, Error> {
    std::panic::catch_unwind(|| read::Reader::from_file(file).map(|r| r.info))
        .unwrap_or(Err(Error::Corrupt))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub rate: u32,
    pub channels: usize,
    /// 1チャンネル当たり。索引のない曲では推定値または不明。
    pub frames: Option<u64>,
    pub title: Option<String>,
}
impl Info {
    pub fn duration(&self) -> Option<Duration> {
        self.frames.map(|n| {
            Duration::new(
                n / self.rate as u64,
                ((n % self.rate as u64) * 1_000_000_000 / self.rate as u64) as u32,
            )
        })
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error {
    NoDevice,
    Disconnected,
    Unsupported {
        format: &'static str,
        duration: Option<Duration>,
    },
    Protected {
        format: &'static str,
        duration: Option<Duration>,
    },
    Corrupt,
    Missing,
    Permission,
    Read,
    InvalidRange,
    Output,
}
impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::NoDevice => "音を出せる機器がありません。接続してから再生してください。",
            Self::Disconnected => {
                "音の出力が途切れました。機器をつなぎ直して再生すると、続きから聴けます。"
            }
            Self::Unsupported { .. } => {
                "この形式の曲は開けません。WAVなどの対応する形式を選んでください。"
            }
            Self::Protected { .. } => "保護された曲は開けません。保護のない曲を選んでください。",
            Self::Corrupt => "曲のデータを読み取れません。元のファイルを確認してください。",
            Self::Missing => "曲が見つかりません。移動先のファイルを選んでください。",
            Self::Permission => {
                "曲を読む権限がありません。ファイルのアクセス権を確認してください。"
            }
            Self::Read => "曲を開けません。保存場所を確認して開き直してください。",
            Self::InvalidRange => "範囲の始まりと終わりを曲の中で順に指定してください。",
            Self::Output => "この機器で再生を始められません。出力先を確認して再生してください。",
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => Self::Missing,
            io::ErrorKind::PermissionDenied => Self::Permission,
            io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => Self::Corrupt,
            _ => Self::Read,
        }
    }
}
#[cfg(test)]
mod tests;
