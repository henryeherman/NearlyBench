// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Hardware-accelerated WebGL2 oscilloscope renderer with graceful 2D Canvas fallback,
// plus a 2D Canvas FFT spectrum renderer with live Teaching Banner frequency markers.

import type { SpectrumBin } from "./dsp";

const VERT_SRC = `#version 300 es
in vec2 a_pos;
void main() {
  gl_Position = vec4(a_pos, 0.0, 1.0);
}
`;

const FRAG_SRC = `#version 300 es
precision mediump float;
uniform vec4 u_color;
out vec4 outColor;
void main() {
  outColor = u_color;
}
`;

export interface ScopeRenderInput {
  ch1: number[];
  ch2: number[];
  ch1Enabled: boolean;
  ch2Enabled: boolean;
  vScaleMax: number;
}

export class WebGlScopeRenderer {
  private canvas: HTMLCanvasElement;
  private gl: WebGL2RenderingContext | null;
  private program: WebGLProgram | null = null;
  private vbo: WebGLBuffer | null = null;
  private posLoc = -1;
  private colorLoc: WebGLUniformLocation | null = null;
  private gridVerts: Float32Array;
  public readonly backend: "webgl2" | "canvas2d";

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    this.gridVerts = WebGlScopeRenderer.buildGridVerts();
    this.gl = canvas.getContext("webgl2", { antialias: true, preserveDrawingBuffer: false });

    if (this.gl && this.initGl(this.gl)) {
      this.backend = "webgl2";
    } else {
      this.gl = null;
      this.backend = "canvas2d";
    }
  }

  private static buildGridVerts(): Float32Array {
    const verts: number[] = [];
    const cols = 10;
    const rows = 8;
    for (let i = 0; i <= cols; i++) {
      const x = -1 + (2 * i) / cols;
      verts.push(x, -1, x, 1);
    }
    for (let j = 0; j <= rows; j++) {
      const y = -1 + (2 * j) / rows;
      verts.push(-1, y, 1, y);
    }
    return new Float32Array(verts);
  }

  private compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader | null {
    const sh = gl.createShader(type);
    if (!sh) return null;
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      gl.deleteShader(sh);
      return null;
    }
    return sh;
  }

  private initGl(gl: WebGL2RenderingContext): boolean {
    const vs = this.compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = this.compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) return false;
    const prog = gl.createProgram();
    if (!prog) return false;
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return false;

    this.program = prog;
    this.vbo = gl.createBuffer();
    this.posLoc = gl.getAttribLocation(prog, "a_pos");
    this.colorLoc = gl.getUniformLocation(prog, "u_color");
    return this.vbo !== null && this.posLoc >= 0 && this.colorLoc !== null;
  }

  private syncSize(): { w: number; h: number } {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = this.canvas.getBoundingClientRect();
    const w = Math.max(300, Math.floor(rect.width * dpr));
    const h = Math.max(180, Math.floor(rect.height * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    return { w, h };
  }

  render(input: ScopeRenderInput): void {
    const { w, h } = this.syncSize();
    if (this.gl && this.program && this.vbo && this.colorLoc) {
      this.renderWebGl(this.gl, w, h, input);
    } else {
      this.renderCanvas2d(w, h, input);
    }
  }

  private drawTraceGl(
    gl: WebGL2RenderingContext,
    samples: number[],
    vMax: number,
    rgba: [number, number, number, number],
  ): void {
    if (samples.length < 2 || !this.colorLoc) return;
    const verts = new Float32Array(samples.length * 2);
    const denom = Math.max(1, samples.length - 1);
    const invV = 1 / Math.max(vMax, 0.1);
    for (let i = 0; i < samples.length; i++) {
      verts[i * 2] = -1 + (2 * i) / denom;
      verts[i * 2 + 1] = Math.max(-0.98, Math.min(0.98, samples[i] * invV));
    }
    gl.bufferData(gl.ARRAY_BUFFER, verts, gl.STREAM_DRAW);
    gl.uniform4f(this.colorLoc, rgba[0], rgba[1], rgba[2], rgba[3]);
    gl.drawArrays(gl.LINE_STRIP, 0, samples.length);
  }

  private renderWebGl(gl: WebGL2RenderingContext, w: number, h: number, input: ScopeRenderInput): void {
    gl.viewport(0, 0, w, h);
    gl.clearColor(0.055, 0.075, 0.11, 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    gl.useProgram(this.program);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.enableVertexAttribArray(this.posLoc);
    gl.vertexAttribPointer(this.posLoc, 2, gl.FLOAT, false, 0, 0);

    // Subtle graticule grid
    gl.bufferData(gl.ARRAY_BUFFER, this.gridVerts, gl.STATIC_DRAW);
    gl.uniform4f(this.colorLoc!, 0.17, 0.22, 0.31, 1.0);
    gl.drawArrays(gl.LINES, 0, this.gridVerts.length / 2);

    // Zero-volt center axis
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, 0, 1, 0, 0, -1, 0, 1]), gl.STREAM_DRAW);
    gl.uniform4f(this.colorLoc!, 0.28, 0.36, 0.48, 1.0);
    gl.drawArrays(gl.LINES, 0, 4);

    if (input.ch1Enabled) {
      this.drawTraceGl(gl, input.ch1, input.vScaleMax, [1.0, 0.83, 0.23, 1.0]);
    }
    if (input.ch2Enabled) {
      this.drawTraceGl(gl, input.ch2, input.vScaleMax, [0.22, 0.85, 0.66, 1.0]);
    }
  }

  private renderCanvas2d(w: number, h: number, input: ScopeRenderInput): void {
    const ctx = this.canvas.getContext("2d");
    if (!ctx) return;
    ctx.fillStyle = "#0e131c";
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = "#2b384f";
    ctx.lineWidth = 1;
    for (let i = 1; i < 10; i++) {
      const x = (w * i) / 10;
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
      ctx.stroke();
    }
    for (let j = 1; j < 8; j++) {
      const y = (h * j) / 8;
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }
    const draw = (arr: number[], color: string) => {
      if (arr.length < 2) return;
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.beginPath();
      const invV = 1 / Math.max(input.vScaleMax, 0.1);
      for (let i = 0; i < arr.length; i++) {
        const x = (i / (arr.length - 1)) * w;
        const y = h * 0.5 * (1 - Math.max(-0.98, Math.min(0.98, arr[i] * invV)));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
    };
    if (input.ch1Enabled) draw(input.ch1, "#ffd43b");
    if (input.ch2Enabled) draw(input.ch2, "#38d9a9");
  }
}

export function renderSpectrumCanvas(
  canvas: HTMLCanvasElement,
  ch1Bins: SpectrumBin[],
  ch2Bins: SpectrumBin[],
  markerHz?: number | null,
  markerLabel?: string | null,
): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(280, Math.floor(rect.width * dpr));
  const h = Math.max(130, Math.floor(rect.height * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  ctx.fillStyle = "#0e131c";
  ctx.fillRect(0, 0, w, h);

  const minDb = -90;
  const maxDb = 20;
  const maxF = Math.max(
    ch1Bins.length > 0 ? ch1Bins[ch1Bins.length - 1].freqHz : 50_000,
    ch2Bins.length > 0 ? ch2Bins[ch2Bins.length - 1].freqHz : 50_000,
  );

  // Horizontal dBV lines
  ctx.strokeStyle = "#222e42";
  ctx.fillStyle = "#8093b0";
  ctx.font = `${Math.round(10 * dpr)}px monospace`;
  for (let db = -80; db <= 20; db += 20) {
    const y = h * (1 - (db - minDb) / (maxDb - minDb));
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(w, y);
    ctx.stroke();
    ctx.fillText(`${db} dBV`, 6 * dpr, y - 3 * dpr);
  }

  const drawBins = (bins: SpectrumBin[], color: string) => {
    if (bins.length < 2) return;
    ctx.strokeStyle = color;
    ctx.lineWidth = 1.6 * dpr;
    ctx.beginPath();
    for (let i = 0; i < bins.length; i++) {
      const x = (bins[i].freqHz / maxF) * w;
      const clamped = Math.max(minDb, Math.min(maxDb, bins[i].dbv));
      const y = h * (1 - (clamped - minDb) / (maxDb - minDb));
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
  };

  drawBins(ch1Bins, "#ffd43b");
  drawBins(ch2Bins, "#38d9a9");

  if (markerHz && markerHz > 0 && markerHz <= maxF) {
    const x = (markerHz / maxF) * w;
    ctx.save();
    ctx.strokeStyle = "#ff6b6b";
    ctx.setLineDash([5 * dpr, 4 * dpr]);
    ctx.lineWidth = 1.5 * dpr;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
    ctx.stroke();
    ctx.fillStyle = "#ff8787";
    ctx.fillText(markerLabel || `${Math.round(markerHz)} Hz`, Math.min(x + 5 * dpr, w - 90 * dpr), 14 * dpr);
    ctx.restore();
  }
}
