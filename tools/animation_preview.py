"""Local HTTP + HTML5 Canvas animation preview tool for BVN Native Online."""

from __future__ import annotations

import argparse
import functools
import http.server
import pathlib
import socketserver
import webbrowser

HTML_PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>BVN Native — Animation Preview (Phase 2)</title>
<style>
  body { font-family: system-ui, sans-serif; background: #181a20; color: #e6e8ef; margin: 0; padding: 16px; }
  .bar { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; margin-bottom: 12px; }
  select, button, label { background: #262a34; color: #e6e8ef; border: 1px solid #3c4252; padding: 6px 10px; border-radius: 6px; font-size: 13px; }
  button { cursor: pointer; }
  button:hover { background: #323846; }
  canvas { background: repeating-conic-gradient(#232730 0% 25%, #1d2028 0% 50%) 50% / 16px 16px; border: 1px solid #3c4252; display: block; }
  .info { margin-top: 8px; font-family: monospace; font-size: 13px; color: #9aa4b8; }
</style>
</head>
<body>
<div class="bar">
  <label>Fighter:
    <select id="charSel">
      <option value="ichigo">ichigo (Sprite 1541)</option>
      <option value="ichigo_bankai">ichigo_bankai (Sprite 499)</option>
    </select>
  </label>
  <label>Clip: <select id="clipSel"></select></label>
  <button id="playBtn">Pause</button>
  <button id="prevBtn">Prev</button>
  <button id="nextBtn">Next</button>
  <label>Speed:
    <select id="speedSel">
      <option value="0.25">0.25x</option>
      <option value="0.5">0.5x</option>
      <option value="1" selected>1.0x (30 FPS)</option>
      <option value="1.5">1.5x</option>
      <option value="2">2.0x</option>
    </select>
  </label>
  <label><input type="checkbox" id="showCol" checked /> Collision (bdmn/atm/AI)</label>
  <label><input type="checkbox" id="showPivot" checked /> Pivot & Bounds</label>
</div>
<canvas id="cv" width="900" height="520"></canvas>
<div class="info" id="info">Loading...</div>
<script>
const cv = document.getElementById('cv');
const ctx = cv.getContext('2d');
const charSel = document.getElementById('charSel');
const clipSel = document.getElementById('clipSel');
const playBtn = document.getElementById('playBtn');
const prevBtn = document.getElementById('prevBtn');
const nextBtn = document.getElementById('nextBtn');
const speedSel = document.getElementById('speedSel');
const showCol = document.getElementById('showCol');
const showPivot = document.getElementById('showPivot');
const info = document.getElementById('info');

let state = { anim: null, atlas: null, col: null, pages: {}, playing: true, clipIdx: 0, framePos: 0, lastTs: 0, acc: 0 };

async function loadChar(cid) {
  const base = `/characters/${cid}`;
  const [anim, atlas, col] = await Promise.all([
    fetch(`${base}/animations.json`).then(r => r.json()),
    fetch(`${base}/atlas.json`).then(r => r.json()),
    fetch(`${base}/collision.json`).then(r => r.json()),
  ]);
  const pages = {};
  await Promise.all(atlas.pages.map(p => new Promise(res => {
    const img = new Image();
    img.onload = () => { pages[p.page] = img; res(); };
    img.src = `${base}/${p.file}`;
  })));
  state = { ...state, anim, atlas, col, pages, clipIdx: 0, framePos: 0 };
  clipSel.innerHTML = anim.clips.map((c, i) => `<option value="${i}">${c.label} (${c.start_frame}..${c.end_frame})</option>`).join('');
  draw();
}

function draw() {
  if (!state.anim) return;
  const clip = state.anim.clips[state.clipIdx];
  const f1 = clip.frames[state.framePos % clip.frames.length];
  const fe = state.atlas.frames[String(f1)];
  ctx.clearRect(0, 0, cv.width, cv.height);
  const ox = Math.floor(cv.width * 0.45), oy = Math.floor(cv.height * 0.65);

  if (fe && !fe.empty && state.pages[fe.page]) {
    const dx = ox - fe.pivot_x, dy = oy - fe.pivot_y;
    ctx.drawImage(state.pages[fe.page], fe.x, fe.y, fe.w, fe.h, dx, dy, fe.w, fe.h);
    if (showPivot.checked) {
      ctx.strokeStyle = '#ffd166';
      ctx.strokeRect(dx, dy, fe.w, fe.h);
    }
  }
  if (showCol.checked && state.col.frames[String(f1)]) {
    const c = state.col.frames[String(f1)];
    for (const r of c.hurtboxes || []) { ctx.strokeStyle = '#06d6a0'; ctx.strokeRect(ox + r.x, oy + r.y, r.w, r.h); }
    for (const r of c.hitboxes || []) { ctx.strokeStyle = '#ef476f'; ctx.strokeRect(ox + r.x, oy + r.y, r.w, r.h); }
    for (const r of c.ai_sensors || []) { ctx.strokeStyle = '#118ab2'; ctx.strokeRect(ox + r.x, oy + r.y, r.w, r.h); }
  }
  if (showPivot.checked) {
    ctx.strokeStyle = '#ffffff';
    ctx.beginPath(); ctx.moveTo(ox - 10, oy); ctx.lineTo(ox + 10, oy); ctx.moveTo(ox, oy - 10); ctx.lineTo(ox, oy + 10); ctx.stroke();
  }
  info.textContent = `Character: ${state.anim.character_id} | Clip: ${clip.label} | Source Frame: ${f1} (${state.framePos + 1}/${clip.frames.length}) | Loop: ${clip.loop_behavior} ${clip.loop_target || ''}`;
}

function tick(ts) {
  if (!state.lastTs) state.lastTs = ts;
  const dt = (ts - state.lastTs) / 1000;
  state.lastTs = ts;
  if (state.playing && state.anim) {
    const step = 1 / (30 * parseFloat(speedSel.value));
    state.acc += dt;
    while (state.acc >= step) {
      state.acc -= step;
      const clip = state.anim.clips[state.clipIdx];
      state.framePos = (state.framePos + 1) % clip.frames.length;
    }
    draw();
  }
  requestAnimationFrame(tick);
}

charSel.onchange = () => loadChar(charSel.value);
clipSel.onchange = () => { state.clipIdx = parseInt(clipSel.value, 10); state.framePos = 0; draw(); };
playBtn.onclick = () => { state.playing = !state.playing; playBtn.textContent = state.playing ? 'Pause' : 'Play'; };
prevBtn.onclick = () => { state.playing = false; playBtn.textContent = 'Play'; const len = state.anim.clips[state.clipIdx].frames.length; state.framePos = (state.framePos - 1 + len) % len; draw(); };
nextBtn.onclick = () => { state.playing = false; playBtn.textContent = 'Play'; const len = state.anim.clips[state.clipIdx].frames.length; state.framePos = (state.framePos + 1) % len; draw(); };
showCol.onchange = draw; showPivot.onchange = draw;
loadChar(charSel.value).then(() => requestAnimationFrame(tick));
</script>
</body>
</html>
"""


class PreviewHandler(http.server.SimpleHTTPRequestHandler):
    def do_GET(self) -> None:
        if self.path in ("/", "/index.html"):
            body = HTML_PAGE.encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        super().do_GET()


def main() -> None:
    parser = argparse.ArgumentParser(description="Local animation preview server.")
    parser.add_argument("--generated", type=pathlib.Path, default=pathlib.Path("generated"))
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--no-browser", action="store_true")
    parser.add_argument("--check", action="store_true", help="Verify generated dir and exit.")
    args = parser.parse_args()

    if args.check:
        if not (args.generated / "characters" / "ichigo" / "atlas.json").is_file():
            raise SystemExit("Missing generated/characters/ichigo/atlas.json")
        print("Animation preview check OK")
        return

    handler = functools.partial(PreviewHandler, directory=str(args.generated.resolve()))
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", args.port), handler) as httpd:
        url = f"http://127.0.0.1:{args.port}/"
        print(f"Animation preview running at {url} (Ctrl+C to stop)")
        if not args.no_browser:
            webbrowser.open(url)
        httpd.serve_forever()


if __name__ == "__main__":
    main()
