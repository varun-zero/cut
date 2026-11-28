"use strict";

const path = require("node:path");
const fs = require("node:fs");

function resolveNativeBinary() {
  const platform = process.platform;
  const arch = process.arch;
  const candidates = [
    path.join(__dirname, `cut-bindings.${platform}-${arch}.node`),
    path.join(__dirname, "cut-bindings.node"),
    path.resolve(__dirname, "../../../target/release/libcut_bindings.so"),
    path.resolve(__dirname, "../../../target/release/libcut_bindings.dylib"),
    path.resolve(__dirname, "../../../target/release/cut_bindings.dll"),
  ];
  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) {
      return require(candidate);
    }
  }
  throw new Error(
    `Unable to locate native cut-bindings addon for ${platform}-${arch}. Build with: cargo build --release -p cut-bindings --features node-napi`
  );
}

const nativeBinding = resolveNativeBinary();

module.exports = {
  bundle: nativeBinding.bundle,
  getCompositions: nativeBinding.getCompositions,
  selectComposition: nativeBinding.selectComposition,
  renderStill: nativeBinding.renderStill,
  renderMedia: nativeBinding.renderMedia,
  planDistributedRender: nativeBinding.planDistributedRender,
  dropBundle: nativeBinding.dropBundle,
};
