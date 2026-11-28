//! Yayıncı kartı (OBS): `http://127.0.0.1:<port>/simdi` saydam bir "şimdi çalıyor" kartı, OBS'te
//! "Tarayıcı kaynağı" olarak eklenir; `/simdi.json` aynı bilgiyi verir. Yalnız bu bilgisayardan
//! erişilir (127.0.0.1), başka hiçbir yere bağlanmaz.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::{OBS, Snapshot, Status, Statuses, set_status};

pub const PORT: u16 = 47333;

pub struct Server {
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Server {
    pub fn start(now: Arc<Mutex<Snapshot>>, st: Statuses) -> Option<Self> {
        let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(e) => {
                set_status(&st, OBS, Status::Error(t!("eklenti.obs_port", port = PORT, hata = e).to_string()));
                return None;
            }
        };
        let _ = listener.set_nonblocking(true);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        set_status(&st, OBS, Status::Ok(format!("http://127.0.0.1:{PORT}/simdi")));
        std::thread::Builder::new()
            .name("yayinci-karti".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((s, _)) => {
                            let _ = s.set_nonblocking(false);
                            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                            serve(s, &now.lock().unwrap().clone());
                        }
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    }
                }
            })
            .ok()?;
        Some(Self { stop })
    }
}

pub(crate) fn json(s: &Snapshot) -> String {
    let t = s.track.as_ref().filter(|_| !s.private);
    serde_json::json!({
        "playing": s.playing && t.is_some(),
        "title": t.map(|t| t.title.clone()),
        "artist": t.map(|t| t.artist.clone()),
        "album": t.map(|t| t.album.clone()),
        "art": t.and_then(|t| t.art.clone()),
        "position_ms": s.pos_ms,
        "duration_ms": t.map_or(0, |t| t.duration_ms),
    })
    .to_string()
}

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Soundify</title>
<style>
html,body{margin:0;background:transparent;font-family:Inter,-apple-system,Segoe UI,sans-serif}
#k{display:flex;align-items:center;gap:16px;padding:14px 18px 14px 14px;margin:8px;border-radius:18px;background:rgba(14,14,18,.78);color:#fff;width:max-content;max-width:520px;transition:opacity .4s}
#k.yok{opacity:0}
img{width:72px;height:72px;border-radius:10px;object-fit:cover;background:#333}
.t{font-weight:700;font-size:19px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:380px}
.a{opacity:.75;font-size:15px;margin-top:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:380px}
.b{height:4px;border-radius:2px;background:rgba(255,255,255,.2);margin-top:10px;width:380px;max-width:100%}
.b i{display:block;height:100%;border-radius:2px;background:#1ed760;width:0}
</style></head><body><div id="k" class="yok"><img id="i"><div><div class="t" id="t"></div><div class="a" id="a"></div><div class="b"><i id="p"></i></div></div></div>
<script>
async function f(){try{const r=await fetch('/simdi.json',{cache:'no-store'});const d=await r.json();
const k=document.getElementById('k');k.className=d.playing?'':'yok';
if(d.title){t.textContent=d.title;a.textContent=d.artist||'';if(d.art&&i.src!==d.art)i.src=d.art;
p.style.width=(d.duration_ms?Math.min(100,100*d.position_ms/d.duration_ms):0)+'%';}}catch(e){}}
setInterval(f,1000);f();
</script></body></html>"#;

fn serve(mut s: TcpStream, now: &Snapshot) {
    let mut line = String::new();
    let _ = BufReader::new(&s).read_line(&mut line);
    let path = line.split_whitespace().nth(1).unwrap_or("/");
    let (status, ctype, body) = match path {
        "/simdi" | "/" => ("200 OK", "text/html; charset=utf-8", PAGE.to_string()),
        "/simdi.json" => ("200 OK", "application/json; charset=utf-8", json(now)),
        _ => ("404 Not Found", "text/plain", "yok".to_string()),
    };
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_session_hides_the_track() {
        let s = Snapshot { track: Some(super::super::TrackInfo { title: "Gizli".into(), ..Default::default() }), playing: true, private: true, ..Default::default() };
        assert!(!json(&s).contains("Gizli"));
    }
}
