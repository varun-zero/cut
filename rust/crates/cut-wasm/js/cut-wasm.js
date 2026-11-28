/**
 * Client-side WebGPU presenter and WebCodecs fMP4 exporter glue for `cut-wasm`.
 */

export class WebGpuCanvasPresenter {
  constructor(canvas, wgslSource) {
    this.canvas = canvas;
    this.wgslSource = wgslSource;
    this.device = null;
    this.context = null;
    this.format = "rgba8unorm";
    this.ctx2d = null;
  }

  async init() {
    if (typeof navigator !== "undefined" && navigator.gpu) {
      const adapter = await navigator.gpu.requestAdapter();
      if (adapter) {
        this.device = await adapter.requestDevice();
        this.context = this.canvas.getContext("webgpu");
        if (this.context) {
          this.format = navigator.gpu.getPreferredCanvasFormat();
          this.context.configure({
            device: this.device,
            format: this.format,
            alphaMode: "premultiplied",
            usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_DST,
          });
          // Compile WGSL shader module upfront so WebGPU pipelines validate cleanly.
          if (this.wgslSource) {
            this.shaderModule = this.device.createShaderModule({ code: this.wgslSource });
          }
          return true;
        }
      }
    }
    this.ctx2d = this.canvas.getContext("2d");
    return false;
  }

  presentRgba(rgba, width, height) {
    if (this.canvas.width !== width) this.canvas.width = width;
    if (this.canvas.height !== height) this.canvas.height = height;

    if (this.device && this.context && this.format === "rgba8unorm") {
      const texture = this.context.getCurrentTexture();
      this.device.queue.writeTexture(
        { texture },
        rgba,
        { bytesPerRow: width * 4, rowsPerImage: height },
        { width, height, depthOrArrayLayers: 1 }
      );
      return;
    }

    if (!this.ctx2d) {
      this.ctx2d = this.canvas.getContext("2d");
    }
    if (this.ctx2d) {
      const imageData = new ImageData(new Uint8ClampedArray(rgba), width, height);
      this.ctx2d.putImageData(imageData, 0, 0);
    }
  }
}

export class WebCodecsMp4Exporter {
  static isSupported() {
    return (
      typeof VideoEncoder !== "undefined" &&
      typeof VideoFrame !== "undefined" &&
      typeof EncodedVideoChunk !== "undefined"
    );
  }

  static async exportPlayer(wasmPlayer, WasmMp4MuxerCtor, options) {
    if (!WebCodecsMp4Exporter.isSupported()) {
      throw new Error("WebCodecs VideoEncoder API is not available in this browser.");
    }
    const codec = options.codec === "vp9" ? "vp9" : "h264";
    const width = Math.max(2, options.width | 0);
    const height = Math.max(2, options.height | 0);
    const fps = Math.max(1, options.fps | 0);
    const startFrame = Math.max(0, options.startFrame ?? 0);
    const endFrame = Math.max(startFrame, options.endFrame | 0);
    const totalFrames = endFrame - startFrame + 1;
    const frameDurationUs = Math.round(1_000_000 / fps);

    const muxer = new WasmMp4MuxerCtor(codec, width, height, fps, null, null, null);
    let encodeError = null;

    const encoder = new VideoEncoder({
      output(chunk) {
        const buf = new Uint8Array(chunk.byteLength);
        chunk.copyTo(buf);
        muxer.push_video_chunk(
          chunk.type === "key",
          chunk.timestamp,
          chunk.duration ?? frameDurationUs,
          buf
        );
      },
      error(err) {
        encodeError = err;
      },
    });

    encoder.configure({
      codec: codec === "vp9" ? "vp09.00.10.08" : "avc1.42001f",
      width,
      height,
      framerate: fps,
      bitrate: options.bitrate ?? 4_000_000,
    });

    for (let i = 0; i < totalFrames; i += 1) {
      if (encodeError) throw encodeError;
      const frameIndex = startFrame + i;
      const rgba = wasmPlayer.render_frame_rgba(frameIndex, width, height);
      const vf = new VideoFrame(new Uint8Array(rgba), {
        format: "RGBA",
        codedWidth: width,
        codedHeight: height,
        timestamp: i * frameDurationUs,
        duration: frameDurationUs,
      });
      encoder.encode(vf, { keyFrame: i % Math.max(1, fps) === 0 });
      vf.close();
      if (typeof options.onProgress === "function") {
        options.onProgress(i + 1, totalFrames);
      }
    }

    await encoder.flush();
    encoder.close();
    if (encodeError) throw encodeError;

    const mp4Bytes = muxer.finalize();
    return new Blob([mp4Bytes], { type: "video/mp4" });
  }
}
