use kitsu_core::server::{FileSource, StreamSource};
use kitsu_core::subtitles::Scan;
use std::sync::Arc;
#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let src: Arc<dyn StreamSource> = Arc::new(FileSource::new(std::path::Path::new(&a[1])).await.unwrap());
    let scan = Scan::start(src);
    if let Some(s) = a.get(2) { scan.focus(s.parse().unwrap()); }
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let t = scan.tracks();
        let p = scan.cues(t.first().map(|x| x.id).unwrap_or(0), 0);
        println!("tracks={} cues={} done={} last={:?}", t.len(), p.cues.len(), p.done, p.cues.last().map(|c| c.start));
        if p.done { break; }
    }
}
