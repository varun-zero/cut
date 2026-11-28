/**
 * `<cut-player>` Web Component backed by `cut-wasm` (WASM + WebGPU + WebCodecs).
 * Styled strictly with CUT's neutral-gray (#0B0B0B/#141414/#2E2E2E) + signal-orange (#FF5A1F) tokens.
 */

import { WebCodecsMp4Exporter, WebGpuCanvasPresenter } from "./cut-wasm.js";

let boundWasmModule = null;

export class CutPlayerElement extends HTMLElement {
  static get observedAttributes() {
    return [
      "composition-id",
      "controls",
      "loop",
      "in-frame",
      "out-frame",
      "playback-rate",
      "volume",
      "muted",
      "input-props",
    ];
  }

  constructor() {
    super();
    this.attachShadow({ mode: "open" });
    this._player = null;
    this._presenter = null;
    this._raf = null;
    this._lastTs = 0;
    this._snapshot = null;
  }

  connectedCallback() {
    this.shadowRoot.innerHTML = `
      <style>
        :host {
          display: block;
          background: #0B0B0B;
          color: #EDEDED;
          border: 1px solid #2E2E2E;
          border-radius: 12px;
          overflow: hidden;
          font-family: ui-sans-serif, system-ui, -apple-system, sans-serif;
        }
        canvas {
          display: block;
          width: 100%;
          height: auto;
          background: #0B0B0B;
        }
        .bar {
          display: flex;
          align-items: center;
          gap: 8px;
          padding: 8px 12px;
          background: #141414;
          border-top: 1px solid #2E2E2E;
        }
        button {
          background: #FF5A1F;
          color: #0B0B0B;
          border: none;
          border-radius: 8px;
          padding: 6px 12px;
          font-weight: 600;
          cursor: pointer;
        }
        button:hover { background: #FF7440; }
        input[type="range"] {
          flex: 1;
          accent-color: #FF5A1F;
        }
        .tc {
          font-family: ui-monospace, monospace;
          font-size: 12px;
          color: #8F8F8F;
        }
      </style>
      <canvas part="canvas"></canvas>
      <div class="bar" part="controls">
        <button type="button" id="play-btn">Play</button>
        <input type="range" id="scrubber" min="0" max="59" value="0" />
        <span class="tc" id="tc">0 / 59</span>
      </div>
    `;
    this._canvas = this.shadowRoot.getElementById("canvas") ?? this.shadowRoot.querySelector("canvas");
    this._playBtn = this.shadowRoot.getElementById("play-btn");
    this._scrubber = this.shadowRoot.getElementById("scrubber");
    this._tc = this.shadowRoot.getElementById("tc");

    this._playBtn.addEventListener("click", () => this.togglePlay());
    this._scrubber.addEventListener("input", (e) => this.seekTo(Number(e.target.value)));

    if (boundWasmModule) {
      void this.attachWasmModule(boundWasmModule);
    }
  }

  disconnectedCallback() {
    if (this._raf !== null) {
      cancelAnimationFrame(this._raf);
      this._raf = null;
    }
  }

  attributeChangedCallback(name, _oldVal, newVal) {
    if (!this._player) return;
    if (name === "loop") this._send({ type: "set_loop", looping: newVal !== null });
    if (name === "playback-rate" && newVal) this.setPlaybackRate(Number(newVal));
    if (name === "volume" && newVal) this.setVolume(Number(newVal));
    if (name === "muted") this.setMuted(newVal !== null);
    if (name === "input-props" && newVal) {
      try {
        this.setInputProps(JSON.parse(newVal));
      } catch (_err) {
        // Ignore partial JSON while editing attributes.
      }
    }
  }

  async attachWasmModule(wasmMod, timelineJson = null) {
    this._wasm = wasmMod;
    this._player = timelineJson
      ? wasmMod.WasmCutPlayer.from_timeline_json(timelineJson)
      : new wasmMod.WasmCutPlayer(this.getAttribute("composition-id") || "CUT", 30, 1280, 720);
    this._presenter = new WebGpuCanvasPresenter(
      this._canvas,
      typeof wasmMod.webgpu_compositor_wgsl === "function" ? wasmMod.webgpu_compositor_wgsl() : ""
    );
    await this._presenter.init();
    this._send({ type: "get_snapshot" });
  }

  play() {
    this._send({ type: "play" });
    this._scheduleLoop();
  }

  pause() {
    this._send({ type: "pause" });
  }

  togglePlay() {
    this._send({ type: "toggle_play" });
    if (this._snapshot?.is_playing) this._scheduleLoop();
  }

  seekTo(frame) {
    this._send({ type: "seek", frame: Math.max(0, Math.floor(frame)) });
  }

  setPlaybackRate(rate) {
    this._send({ type: "set_rate", rate: Number(rate) });
  }

  setVolume(volume) {
    this._send({ type: "set_volume", volume: Number(volume) });
  }

  setMuted(muted) {
    this._send({ type: "set_muted", muted: Boolean(muted) });
  }

  setInOutRange(inFrame, outFrame) {
    this._send({ type: "set_range", in_frame: Math.floor(inFrame), out_frame: Math.floor(outFrame) });
  }

  setInputProps(props) {
    this._send({ type: "set_props", props: props ?? {} });
  }

  async exportMp4(options = {}) {
    if (!this._player || !this._wasm?.WasmMp4Muxer) {
      throw new Error("WASM player is not attached.");
    }
    const snap = this._snapshot || this._send({ type: "get_snapshot" });
    return WebCodecsMp4Exporter.exportPlayer(this._player, this._wasm.WasmMp4Muxer, {
      codec: options.codec ?? "h264",
      width: options.width ?? snap.width,
      height: options.height ?? snap.height,
      fps: options.fps ?? Math.round(snap.fps),
      startFrame: options.startFrame ?? snap.in_frame,
      endFrame: options.endFrame ?? snap.out_frame,
      bitrate: options.bitrate,
      onProgress: options.onProgress,
    });
  }

  _send(cmd) {
    if (!this._player) return null;
    const raw = this._player.handle_player_command(JSON.stringify(cmd));
    const snap = JSON.parse(raw);
    this._snapshot = snap;
    this._renderFrame(snap);
    this._emitEvents(snap.events || []);
    return snap;
  }

  _renderFrame(snap) {
    if (this._presenter && this._player) {
      const rgba = this._player.render_current_frame_rgba();
      this._presenter.presentRgba(rgba, snap.width, snap.height);
    }
    if (this._playBtn) this._playBtn.textContent = snap.is_playing ? "Pause" : "Play";
    if (this._scrubber) {
      this._scrubber.min = String(snap.in_frame);
      this._scrubber.max = String(snap.out_frame);
      this._scrubber.value = String(snap.current_frame);
    }
    if (this._tc) {
      this._tc.textContent = `${snap.current_frame} / ${snap.out_frame}`;
    }
  }

  _emitEvents(events) {
    for (const ev of events) {
      const eventName = String(ev.type || "").replace(/_/g, "");
      this.dispatchEvent(new CustomEvent(eventName, { detail: ev, bubbles: true }));
    }
  }

  _scheduleLoop() {
    if (this._raf !== null) return;
    this._lastTs = performance.now();
    const tick = (now) => {
      const dt = Math.min(0.1, Math.max(0, (now - this._lastTs) / 1000));
      this._lastTs = now;
      if (this._snapshot?.is_playing) {
        this._send({ type: "step", dt_secs: dt });
        if (this._snapshot?.is_playing) {
          this._raf = requestAnimationFrame(tick);
          return;
        }
      }
      this._raf = null;
    };
    this._raf = requestAnimationFrame(tick);
  }
}

export function registerCutPlayerElement(wasmModule = null) {
  if (wasmModule) boundWasmModule = wasmModule;
  if (typeof customElements !== "undefined" && !customElements.get("cut-player")) {
    customElements.define("cut-player", CutPlayerElement);
  }
}
