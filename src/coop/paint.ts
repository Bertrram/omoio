/// Paints a decoded picture, brightness and then each colour plane at half the
/// size both ways, with HD television's colours (ITU-R BT.709, 16 to 235).
/// The graphics card turns the colours where there is one.

const VERTEX = `attribute vec2 at;
varying vec2 of;
void main() {
  of = vec2(at.x + 1.0, 1.0 - at.y) / 2.0;
  gl_Position = vec4(at, 0.0, 1.0);
}`;

const FRAGMENT = `precision mediump float;
varying vec2 of;
uniform sampler2D y, u, v;
void main() {
  float light = 1.164384 * (texture2D(y, of).r - 0.062745);
  float blue = texture2D(u, of).r - 0.501961;
  float red = texture2D(v, of).r - 0.501961;
  gl_FragColor = vec4(light + 1.792741 * red, light - 0.213249 * blue - 0.532909 * red, light + 2.112402 * blue, 1.0);
}`;

export class Painter {
  private gl: WebGLRenderingContext;
  private size = "";

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { alpha: false, antialias: false, depth: false, preserveDrawingBuffer: true });
    if (!gl) throw new Error("no WebGL");
    this.gl = gl;
    const program = gl.createProgram()!;
    for (const [kind, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, FRAGMENT],
    ] as const) {
      const shader = gl.createShader(kind)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    gl.useProgram(program);
    // One triangle that covers the whole canvas.
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const at = gl.getAttribLocation(program, "at");
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    ["y", "u", "v"].forEach((name, unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
      for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
      for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, filter, gl.LINEAR);
      gl.uniform1i(gl.getUniformLocation(program, name), unit);
    });
  }

  paint(planes: Uint8Array, width: number, height: number) {
    const half = [width >> 1, height >> 1];
    const luma = width * height;
    const chroma = half[0] * half[1];
    if (planes.length < luma + 2 * chroma) return;
    const gl = this.gl;
    const size = `${width}x${height}`;
    // The page empties the canvas when a visit rests (visit.ts).
    const fresh = size !== this.size || this.canvas.width !== width || this.canvas.height !== height;
    if (fresh) {
      this.size = size;
      this.canvas.width = width;
      this.canvas.height = height;
      gl.viewport(0, 0, width, height);
    }
    const all = [
      [width, height, 0],
      [half[0], half[1], luma],
      [half[0], half[1], luma + chroma],
    ];
    all.forEach(([wide, high, from], unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      const plane = planes.subarray(from, from + wide * high);
      if (fresh) gl.texImage2D(gl.TEXTURE_2D, 0, gl.LUMINANCE, wide, high, 0, gl.LUMINANCE, gl.UNSIGNED_BYTE, plane);
      else gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, wide, high, gl.LUMINANCE, gl.UNSIGNED_BYTE, plane);
    });
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
