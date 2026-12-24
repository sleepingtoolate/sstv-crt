(function () {
  "use strict";

  var SAMPLE_RATE = 44100;
  var MODES = {
    "martin-m1": { name: "MARTIN M1", vis: 44, w: 320, h: 256, sync: 4.862, porch: 0.572, septr: 0.572, scan: 146.432, chroma: 0, chromaPorch: 0, line: 446.446, kind: "martin" },
    "robot-36": { name: "ROBOT 36", vis: 8, w: 320, h: 240, sync: 9.0, porch: 3.0, septr: 4.5, scan: 88.0, chroma: 44.0, chromaPorch: 1.5, line: 150.0, kind: "robot36" },
    "robot-8": { name: "ROBOT 8 B&W", vis: 2, w: 160, h: 120, sync: 7.0, porch: 0, septr: 0, scan: 60.0, chroma: 0, chromaPorch: 0, line: 67.0, kind: "robot8" }
  };

  var state = {
    image: null,
    mode: "martin-m1",
    card: "orbital-card",
    theme: "pvm",
    samples: null,
    decoded: null,
    playing: false,
    audioCtx: null,
    source: null,
    startedAt: 0,
    speed: 1,
    waterfall: [],
    raf: 0,
    rx: null,
    syncHoldUntil: 0
  };

  var crt = document.getElementById("crt");
  var crtCtx = crt.getContext("2d");
  var water = document.getElementById("waterfall");
  var waterCtx = water.getContext("2d");

  function $(id) { return document.getElementById(id); }

  function visBits(code) {
    var bits = [];
    var ones = 0;
    for (var i = 0; i < 7; i++) {
      var bit = ((code >> i) & 1) === 1;
      bits.push(bit);
      if (bit) ones++;
    }
    bits.push(ones % 2 === 1);
    return bits;
  }

  function pixelToFreq(v) {
    return 1500 + (v * 800) / 255;
  }

  function freqToPixel(f) {
    var t = Math.max(0, Math.min(1, (f - 1500) / 800));
    return Math.round(t * 255);
  }

  function msToSamples(ms) {
    return Math.round(ms * 0.001 * SAMPLE_RATE);
  }

  function PhaseOsc() {
    this.phase = 0;
  }
  PhaseOsc.prototype.tone = function (freq, count, out) {
    var step = 2 * Math.PI * freq / SAMPLE_RATE;
    for (var i = 0; i < count; i++) {
      out.push(Math.sin(this.phase) * 0.85);
      this.phase += step;
      if (this.phase >= 2 * Math.PI) this.phase -= 2 * Math.PI;
    }
  };

  function rgbToYcbcr(r, g, b) {
    var y = 16 + 0.003906 * (65.738 * r + 129.057 * g + 25.064 * b);
    var cb = 128 + 0.003906 * (-37.945 * r - 74.494 * g + 112.439 * b);
    var cr = 128 + 0.003906 * (112.439 * r - 94.154 * g - 18.285 * b);
    return [clamp8(y), clamp8(cb), clamp8(cr)];
  }
  function ycbcrToRgb(y, cb, cr) {
    var u = cb - 128, v = cr - 128;
    return [clamp8(y + 1.402 * v), clamp8(y - 0.344136 * u - 0.714136 * v), clamp8(y + 1.772 * u)];
  }
  function clamp8(v) { return Math.max(0, Math.min(255, Math.round(v))); }

  function encodeImage(img, modeName) {
    var mode = MODES[modeName];
    var osc = new PhaseOsc();
    var out = [];
    osc.tone(1900, msToSamples(300), out);
    osc.tone(1200, msToSamples(10), out);
    osc.tone(1900, msToSamples(300), out);
    osc.tone(1200, msToSamples(30), out);
    visBits(mode.vis).forEach(function (bit) {
      osc.tone(bit ? 1100 : 1300, msToSamples(30), out);
    });
    osc.tone(1200, msToSamples(30), out);
    if (mode.kind === "martin") encodeMartin(img, mode, osc, out);
    else if (mode.kind === "robot36") encodeRobot36(img, mode, osc, out);
    else encodeRobot8(img, mode, osc, out);
    return out;
  }

  function scanChannel(img, y, ch, mode, osc, out, scanMs) {
    var total = Math.max(msToSamples(scanMs), mode.w);
    for (var x = 0; x < mode.w; x++) {
      var start = Math.floor(x * total / mode.w);
      var end = Math.floor((x + 1) * total / mode.w);
      var p = img[(y * mode.w + x) * 3 + ch];
      osc.tone(pixelToFreq(p), end - start, out);
    }
  }

  function encodeMartin(img, mode, osc, out) {
    for (var y = 0; y < mode.h; y++) {
      osc.tone(1200, msToSamples(mode.sync), out);
      osc.tone(1500, msToSamples(mode.porch), out);
      scanChannel(img, y, 1, mode, osc, out, mode.scan);
      osc.tone(1500, msToSamples(mode.septr), out);
      scanChannel(img, y, 2, mode, osc, out, mode.scan);
      osc.tone(1500, msToSamples(mode.septr), out);
      scanChannel(img, y, 0, mode, osc, out, mode.scan);
      osc.tone(1500, msToSamples(mode.septr), out);
    }
  }

  function encodeRobot8(img, mode, osc, out) {
    for (var y = 0; y < mode.h; y++) {
      osc.tone(1200, msToSamples(mode.sync), out);
      var total = Math.max(msToSamples(mode.scan), mode.w);
      for (var x = 0; x < mode.w; x++) {
        var start = Math.floor(x * total / mode.w);
        var end = Math.floor((x + 1) * total / mode.w);
        var i = (y * mode.w + x) * 3;
        var luma = Math.round(0.299 * img[i] + 0.587 * img[i + 1] + 0.114 * img[i + 2]);
        osc.tone(pixelToFreq(luma), end - start, out);
      }
    }
  }

  function encodeRobot36(img, mode, osc, out) {
    for (var y = 0; y < mode.h; y++) {
      osc.tone(1200, msToSamples(mode.sync), out);
      osc.tone(1500, msToSamples(mode.porch), out);
      var totalY = Math.max(msToSamples(mode.scan), mode.w);
      for (var x = 0; x < mode.w; x++) {
        var i = (y * mode.w + x) * 3;
        var ycc = rgbToYcbcr(img[i], img[i + 1], img[i + 2]);
        var start = Math.floor(x * totalY / mode.w);
        var end = Math.floor((x + 1) * totalY / mode.w);
        osc.tone(pixelToFreq(ycc[0]), end - start, out);
      }
      var even = y % 2 === 0;
      osc.tone(even ? 1500 : 2300, msToSamples(mode.septr), out);
      osc.tone(1900, msToSamples(mode.chromaPorch), out);
      var y2 = even ? Math.min(mode.h - 1, y + 1) : Math.max(0, y - 1);
      var totalC = Math.max(msToSamples(mode.chroma), mode.w);
      for (x = 0; x < mode.w; x++) {
        var a = rgbToYcbcr(img[(y * mode.w + x) * 3], img[(y * mode.w + x) * 3 + 1], img[(y * mode.w + x) * 3 + 2]);
        var b = rgbToYcbcr(img[(y2 * mode.w + x) * 3], img[(y2 * mode.w + x) * 3 + 1], img[(y2 * mode.w + x) * 3 + 2]);
        var c = even ? Math.round((a[2] + b[2]) / 2) : Math.round((a[1] + b[1]) / 2);
        start = Math.floor(x * totalC / mode.w);
        end = Math.floor((x + 1) * totalC / mode.w);
        osc.tone(pixelToFreq(c), start === end ? 1 : end - start, out);
      }
    }
  }

  function applyChannel(samples, noise, fade, slantPct) {
    var out = samples.slice();
    if (Math.abs(slantPct) > 0.001) {
      var ratio = 1 + slantPct / 100;
      var n = Math.max(1, Math.round(out.length * ratio));
      var rs = new Array(n);
      for (var i = 0; i < n; i++) {
        var src = i / ratio;
        var i0 = Math.min(out.length - 1, Math.floor(src));
        var i1 = Math.min(out.length - 1, i0 + 1);
        var t = src - i0;
        rs[i] = out[i0] + (out[i1] - out[i0]) * t;
      }
      out = rs;
    }
    if (fade > 0) {
      var env = 1;
      for (i = 0; i < out.length; i++) {
        if (i % 4000 === 0) env = 0.55 * env + 0.45 * (1 - fade + fade * Math.random());
        out[i] *= env;
      }
    }
    if (noise > 0) {
      var amp = noise * 0.18;
      for (i = 0; i < out.length; i++) out[i] += (Math.random() * 2 - 1) * amp;
    }
    return out;
  }

  function demodulate(samples) {
    var freq = new Array(samples.length);
    var i1 = 0, i2 = 0, i3 = 0, q1 = 0, q2 = 0, q3 = 0, phaseOsc = 0, prev = 0;
    var alpha = 1 - Math.exp(-2 * Math.PI * 700 / SAMPLE_RATE);
    var step = 2 * Math.PI * 1900 / SAMPLE_RATE;
    for (var n = 0; n < samples.length; n++) {
      var i = samples[n] * Math.cos(phaseOsc);
      var q = samples[n] * -Math.sin(phaseOsc);
      i1 += alpha * (i - i1); i2 += alpha * (i1 - i2); i3 += alpha * (i2 - i3);
      q1 += alpha * (q - q1); q2 += alpha * (q1 - q2); q3 += alpha * (q2 - q3);
      var iLp = i3, qLp = q3;
      phaseOsc += step;
      if (phaseOsc >= 2 * Math.PI) phaseOsc -= 2 * Math.PI;
      var ph = Math.atan2(qLp, iLp);
      var d = ph - prev;
      if (d > Math.PI) d -= 2 * Math.PI;
      if (d < -Math.PI) d += 2 * Math.PI;
      prev = ph;
      var inst = 1900 + d * SAMPLE_RATE / (2 * Math.PI);
      freq[n] = Math.max(800, Math.min(2800, inst));
    }
    var win = Math.max(5, Math.round(SAMPLE_RATE * 0.00080));
    var sm = new Array(freq.length);
    var acc = 0;
    for (n = 0; n < freq.length; n++) {
      acc += freq[n];
      if (n >= win) acc -= freq[n - win];
      sm[n] = acc / Math.min(n + 1, win);
    }
    return sm;
  }

  function meanFreq(freq, start, len) {
    var s = Math.max(0, Math.min(freq.length - 1, start));
    var e = Math.max(s + 1, Math.min(freq.length, s + Math.max(1, len)));
    var vals = freq.slice(s, e).sort(function (a, b) { return a - b; });
    return vals[Math.floor(vals.length / 2)];
  }

  function toneScore(freq, start, len, target, tol) {
    var end = Math.min(freq.length, start + len);
    if (end <= start) return 0;
    var hit = 0;
    for (var i = start; i < end; i++) if (Math.abs(freq[i] - target) <= tol) hit++;
    return hit / (end - start);
  }

  function detectVis(freq) {
    var leader = msToSamples(300);
    var br = msToSamples(10);
    var bit = msToSamples(30);
    var hop = 80;
    var limit = freq.length - (leader + br + leader + bit * 10);
    var best = -1, bestScore = 0;
    for (var i = 0; i < limit; i += hop) {
      var score = toneScore(freq, i, Math.floor(leader / 2), 1900, 80);
      if (score > 0.7) {
        var s2 = toneScore(freq, i + leader, br, 1200, 70);
        var s3 = toneScore(freq, i + leader + br, Math.floor(leader / 2), 1900, 80);
        if (s2 > 0.4 && s3 > 0.6 && score + s2 + s3 > bestScore) {
          bestScore = score + s2 + s3;
          best = i;
        }
      }
    }
    if (best < 0) return null;
    var visStart = best + leader + br + leader;
    var code = 0;
    for (var b = 0; b < 7; b++) {
      var f = meanFreq(freq, visStart + bit * (b + 1) + Math.floor(bit / 5), Math.floor(bit * 3 / 5));
      if (Math.abs(f - 1100) < Math.abs(f - 1300)) code |= 1 << b;
    }
    return { code: code, imageStart: visStart + bit * 10 };
  }

  function findSync(freq, from, syncMs) {
    var syncN = Math.max(8, msToSamples(syncMs));
    var window = msToSamples(12);
    var start = Math.max(0, from);
    var end = Math.min(freq.length - syncN, start + window);
    var bestI = start, best = -1;
    for (var i = start; i <= end; i += Math.max(1, Math.floor(syncN / 8))) {
      var score = toneScore(freq, i, syncN, 1200, 55);
      if (score > best) { best = score; bestI = i; }
    }
    return bestI;
  }

  function sampleScan(freq, start, scanMs, width) {
    var total = Math.max(msToSamples(scanMs), width);
    var out = new Array(width);
    for (var x = 0; x < width; x++) {
      var a = start + Math.floor(x * total / width);
      var b = start + Math.floor((x + 1) * total / width);
      var margin = Math.max(1, Math.floor((b - a) / 6));
      out[x] = freqToPixel(meanFreq(freq, a + margin, Math.max(1, b - a - 2 * margin)));
    }
    return out;
  }

  function makeDecoder(freq, modeName, slantPct) {
    var mode = MODES[modeName];
    var vis = detectVis(freq);
    var rgb = new Uint8ClampedArray(mode.w * mode.h * 4);
    var yPlane = new Uint8Array(mode.w * mode.h);
    var cbPlane = new Uint8Array(mode.w * mode.h);
    var crPlane = new Uint8Array(mode.w * mode.h);
    for (var i = 0; i < cbPlane.length; i++) { cbPlane[i] = 128; crPlane[i] = 128; }
    return {
      modeName: modeName,
      slantPct: slantPct,
      vis: vis,
      locked: !!(vis && vis.code === mode.vis),
      cursor: vis ? vis.imageStart : 0,
      line: 0,
      rgb: rgb,
      yPlane: yPlane,
      cbPlane: cbPlane,
      crPlane: crPlane,
      lastHz: 1200
    };
  }

  function decodeProgressive(freq, modeName, slantPct, uptoSample) {
    var rx = makeDecoder(freq, modeName, slantPct);
    advanceDecoder(rx, freq, uptoSample);
    return decoderSnapshot(rx);
  }

  function decoderSnapshot(rx) {
    var mode = MODES[rx.modeName];
    return {
      rgb: rx.rgb,
      lines: rx.line,
      locked: rx.locked,
      vis: rx.vis ? rx.vis.code : null,
      hz: rx.lastHz,
      width: mode.w,
      height: mode.h
    };
  }

  function advanceDecoder(rx, freq, uptoSample) {
    var mode = MODES[rx.modeName];
    var scale = 1 + rx.slantPct / 100;
    var lineSamples = Math.round(mode.line * scale * 0.001 * SAMPLE_RATE);
    var rgb = rx.rgb;
    var yPlane = rx.yPlane;
    var cbPlane = rx.cbPlane;
    var crPlane = rx.crPlane;
    for (var line = rx.line; line < mode.h; line++) {
      if (rx.cursor > uptoSample) break;
      var sync = findSync(freq, Math.max(0, rx.cursor - msToSamples(4 * scale)), mode.sync * scale);
      var cursor = sync;
      rx.lastHz = freq[Math.min(freq.length - 1, cursor)] || 1200;
      if (mode.kind === "martin") {
        var t = cursor + msToSamples(mode.sync * scale) + msToSamples(mode.porch * scale);
        var g = sampleScan(freq, t, mode.scan * scale, mode.w);
        t += msToSamples(mode.scan * scale) + msToSamples(mode.septr * scale);
        var b = sampleScan(freq, t, mode.scan * scale, mode.w);
        t += msToSamples(mode.scan * scale) + msToSamples(mode.septr * scale);
        var r = sampleScan(freq, t, mode.scan * scale, mode.w);
        for (var x = 0; x < mode.w; x++) {
          var o = (line * mode.w + x) * 4;
          rgb[o] = r[x]; rgb[o + 1] = g[x]; rgb[o + 2] = b[x]; rgb[o + 3] = 255;
        }
      } else if (mode.kind === "robot8") {
        t = cursor + msToSamples(mode.sync * scale);
        var yy = sampleScan(freq, t, mode.scan * scale, mode.w);
        for (x = 0; x < mode.w; x++) {
          o = (line * mode.w + x) * 4;
          rgb[o] = rgb[o + 1] = rgb[o + 2] = yy[x]; rgb[o + 3] = 255;
        }
      } else {
        t = cursor + msToSamples(mode.sync * scale) + msToSamples(mode.porch * scale);
        yy = sampleScan(freq, t, mode.scan * scale, mode.w);
        t += msToSamples(mode.scan * scale) + msToSamples(mode.septr * scale) + msToSamples(mode.chromaPorch * scale);
        var c = sampleScan(freq, t, mode.chroma * scale, mode.w);
        var even = line % 2 === 0;
        for (x = 0; x < mode.w; x++) {
          var idx = line * mode.w + x;
          yPlane[idx] = yy[x];
          if (even) {
            crPlane[idx] = c[x];
            if (line + 1 < mode.h) crPlane[(line + 1) * mode.w + x] = c[x];
          } else {
            cbPlane[idx] = c[x];
            cbPlane[(line - 1) * mode.w + x] = c[x];
          }
        }
        for (var ly = 0; ly <= line; ly++) {
          for (x = 0; x < mode.w; x++) {
            idx = ly * mode.w + x;
            var px = ycbcrToRgb(yPlane[idx], cbPlane[idx], crPlane[idx]);
            o = idx * 4;
            rgb[o] = px[0]; rgb[o + 1] = px[1]; rgb[o + 2] = px[2]; rgb[o + 3] = 255;
          }
        }
      }
      rx.line = line + 1;
      rx.cursor = cursor + Math.max(1, lineSamples);
    }
  }

  function themePixel(r, g, b, theme) {
    if (theme === "p31") {
      var y = 0.299 * r + 0.587 * g + 0.114 * b;
      return [y * 0.25, y, y * 0.35];
    }
    if (theme === "p3") {
      y = 0.299 * r + 0.587 * g + 0.114 * b;
      return [y, y * 0.72, y * 0.18];
    }
    if (theme === "paper") {
      y = 0.299 * r + 0.587 * g + 0.114 * b;
      return [y, y, y];
    }
    return [r, g, b];
  }

  function paintCrt(decoded) {
    var w = crt.width, h = crt.height;
    var img = crtCtx.createImageData(w, h);
    var mode = MODES[state.mode];
    var src = decoded ? decoded.rgb : null;
    var lines = decoded ? decoded.lines : 0;
    for (var y = 0; y < h; y++) {
      var sy = Math.min(mode.h - 1, Math.floor(y * mode.h / h));
      for (var x = 0; x < w; x++) {
        var sx = Math.min(mode.w - 1, Math.floor(x * mode.w / w));
        var o = (y * w + x) * 4;
        var r = 4, g = 8, b = 6;
        if (src && sy < lines) {
          var so = (sy * mode.w + sx) * 4;
          var tp = themePixel(src[so], src[so + 1], src[so + 2], state.theme);
          r = tp[0]; g = tp[1]; b = tp[2];
          if (sy === lines - 1) {
            r = Math.min(255, r + 50);
            g = Math.min(255, g + 50);
            b = Math.min(255, b + 30);
          }
        }
        img.data[o] = r; img.data[o + 1] = g; img.data[o + 2] = b; img.data[o + 3] = 255;
      }
    }
    crtCtx.putImageData(img, 0, 0);
  }

  function fftBins(samples, start) {
    var n = 512;
    var re = new Array(n), im = new Array(n);
    for (var i = 0; i < n; i++) {
      var s = start + i < samples.length ? samples[start + i] : 0;
      var hann = 0.5 - 0.5 * Math.cos(2 * Math.PI * i / (n - 1));
      re[i] = s * hann; im[i] = 0;
    }
    fft(re, im);
    var bins = new Array(64);
    var peak = 1e-6;
    for (i = 0; i < 64; i++) {
      var f0 = 1000 + 1500 * i / 64;
      var f1 = 1000 + 1500 * (i + 1) / 64;
      var k0 = Math.floor(f0 * n / SAMPLE_RATE);
      var k1 = Math.max(k0 + 1, Math.ceil(f1 * n / SAMPLE_RATE));
      var mag = 0;
      for (var k = k0; k < k1 && k < n / 2; k++) mag += Math.sqrt(re[k] * re[k] + im[k] * im[k]);
      bins[i] = mag;
      if (mag > peak) peak = mag;
    }
    for (i = 0; i < 64; i++) bins[i] /= peak;
    return bins;
  }

  function fft(re, im) {
    var n = re.length;
    var j = 0;
    for (var i = 1; i < n; i++) {
      var bit = n >> 1;
      while (j & bit) { j ^= bit; bit >>= 1; }
      j ^= bit;
      if (i < j) {
        var tr = re[i]; re[i] = re[j]; re[j] = tr;
        var ti = im[i]; im[i] = im[j]; im[j] = ti;
      }
    }
    for (var len = 2; len <= n; len <<= 1) {
      var ang = -2 * Math.PI / len;
      var wlenRe = Math.cos(ang), wlenIm = Math.sin(ang);
      for (i = 0; i < n; i += len) {
        var wRe = 1, wIm = 0;
        for (var k = 0; k < len / 2; k++) {
          var uRe = re[i + k], uIm = im[i + k];
          var vRe = re[i + k + len / 2] * wRe - im[i + k + len / 2] * wIm;
          var vIm = re[i + k + len / 2] * wIm + im[i + k + len / 2] * wRe;
          re[i + k] = uRe + vRe; im[i + k] = uIm + vIm;
          re[i + k + len / 2] = uRe - vRe; im[i + k + len / 2] = uIm - vIm;
          var nRe = wRe * wlenRe - wIm * wlenIm;
          wIm = wRe * wlenIm + wIm * wlenRe;
          wRe = nRe;
        }
      }
    }
  }

  function paintWaterfall() {
    var w = water.width, h = water.height;
    waterCtx.fillStyle = "#050705";
    waterCtx.fillRect(0, 0, w, h);
    var cols = state.waterfall.length;
    for (var x = 0; x < cols; x++) {
      var bins = state.waterfall[x];
      for (var y = 0; y < 64; y++) {
        var v = bins[63 - y];
        var yy = Math.floor(y * h / 64);
        var hh = Math.ceil(h / 64);
        var c = Math.floor(v * 255);
        waterCtx.fillStyle = "rgb(" + Math.floor(c * 0.7) + "," + c + "," + Math.floor(c * 0.25) + ")";
        waterCtx.fillRect(Math.floor(x * w / Math.max(cols, 1)), yy, Math.ceil(w / Math.max(cols, 1)), hh);
      }
    }
  }

  function resizeToMode(src, sw, sh, dw, dh) {
    var out = new Uint8Array(dw * dh * 3);
    for (var y = 0; y < dh; y++) {
      var fy = (dh === 1) ? 0 : y * (sh - 1) / (dh - 1);
      var y0 = Math.floor(fy), y1 = Math.min(sh - 1, y0 + 1), ty = fy - y0;
      for (var x = 0; x < dw; x++) {
        var fx = (dw === 1) ? 0 : x * (sw - 1) / (dw - 1);
        var x0 = Math.floor(fx), x1 = Math.min(sw - 1, x0 + 1), tx = fx - x0;
        for (var c = 0; c < 3; c++) {
          var p00 = src[(y0 * sw + x0) * 3 + c];
          var p10 = src[(y0 * sw + x1) * 3 + c];
          var p01 = src[(y1 * sw + x0) * 3 + c];
          var p11 = src[(y1 * sw + x1) * 3 + c];
          var top = p00 + (p10 - p00) * tx;
          var bot = p01 + (p11 - p01) * tx;
          out[(y * dw + x) * 3 + c] = Math.round(top + (bot - top) * ty);
        }
      }
    }
    return out;
  }

  function loadCard(name) {
    return fetch("/api/card/" + name).then(function (r) {
      if (!r.ok) throw new Error("card fetch failed");
      return r.blob();
    }).then(blobToImage).catch(function () {
      return proceduralCard(name);
    });
  }

  function blobToImage(blob) {
    return new Promise(function (resolve, reject) {
      var url = URL.createObjectURL(blob);
      var im = new Image();
      im.onload = function () {
        var c = document.createElement("canvas");
        c.width = im.width; c.height = im.height;
        var g = c.getContext("2d");
        g.drawImage(im, 0, 0);
        var data = g.getImageData(0, 0, im.width, im.height).data;
        var rgb = new Uint8Array(im.width * im.height * 3);
        for (var i = 0, j = 0; i < data.length; i += 4, j += 3) {
          rgb[j] = data[i]; rgb[j + 1] = data[i + 1]; rgb[j + 2] = data[i + 2];
        }
        URL.revokeObjectURL(url);
        resolve({ w: im.width, h: im.height, rgb: rgb });
      };
      im.onerror = reject;
      im.src = url;
    });
  }

  function proceduralCard(name) {
    var w = 320, h = 256;
    var rgb = new Uint8Array(w * h * 3);
    for (var y = 0; y < h; y++) {
      for (var x = 0; x < w; x++) {
        var i = (y * w + x) * 3;
        if (name === "lunar-recon") {
          var v = Math.floor(80 + 80 * Math.sin(x / 18) * Math.cos(y / 14));
          rgb[i] = rgb[i + 1] = rgb[i + 2] = v;
        } else if (name === "horizon-grid") {
          rgb[i] = y < 140 ? 200 : 30; rgb[i + 1] = y < 140 ? 120 : 80; rgb[i + 2] = 40;
        } else if (name === "lab-blueprint") {
          rgb[i] = 10; rgb[i + 1] = (x % 16 === 0 || y % 16 === 0) ? 90 : 24; rgb[i + 2] = 40;
        } else {
          var bars = [[192,192,192],[192,192,0],[0,192,192],[0,192,0],[192,0,192],[192,0,0],[0,0,192]];
          var b = bars[Math.min(6, Math.floor(x / (w / 7)))];
          if (y < 100) { rgb[i] = b[0]; rgb[i + 1] = b[1]; rgb[i + 2] = b[2]; }
          else { rgb[i] = 16; rgb[i + 1] = 22; rgb[i + 2] = 18; }
        }
      }
    }
    return Promise.resolve({ w: w, h: h, rgb: rgb });
  }

  function currentSourceRgb() {
    var mode = MODES[state.mode];
    return resizeToMode(state.image.rgb, state.image.w, state.image.h, mode.w, mode.h);
  }

  function setStatus(text) { $("status-line").textContent = text; }

  function stopPlayback() {
    state.playing = false;
    if (state.source) {
      state.source.onended = null;
      try { state.source.stop(); } catch (e) {}
      state.source = null;
    }
    if (state.raf) cancelAnimationFrame(state.raf);
    state.raf = 0;
    if (state.decoded) paintCrt(state.decoded);
    setStatus("STANDBY");
  }

  function transmit() {
    if (!state.image) return;
    stopPlayback();
    setStatus("ENCODING");
    var mode = MODES[state.mode];
    $("ro-mode").textContent = mode.name;
    var rgb = currentSourceRgb();
    var clean = encodeImage(rgb, state.mode);
    var noise = Number($("k-noise").value) / 100;
    var fade = Number($("k-fade").value) / 100;
    var slant = Number($("k-slant").value) / 100;
    state.samples = applyChannel(clean, noise, fade, slant);
    state.freq = demodulate(state.samples);
    state.waterfall = [];
    state.rx = makeDecoder(state.freq, state.mode, Number($("k-rxslant").value) / 100);
    state.playing = true;
    state.speed = Number($("speed-select").value);
    setStatus("TRANSMITTING");
    if ($("loop-audio").checked) playAudio(state.samples, state.speed);
    else state.startedAt = performance.now();
    tick();
  }

  function playAudio(samples, speed) {
    var Ctx = window.AudioContext || window.webkitAudioContext;
    if (!state.audioCtx) state.audioCtx = new Ctx();
    var ctx = state.audioCtx;
    var buffer = ctx.createBuffer(1, samples.length, SAMPLE_RATE);
    var ch = buffer.getChannelData(0);
    for (var i = 0; i < samples.length; i++) ch[i] = samples[i];
    var src = ctx.createBufferSource();
    src.buffer = buffer;
    src.playbackRate.value = speed;
    src.connect(ctx.destination);
    src.start();
    state.source = src;
    state.startedAt = performance.now();
    src.onended = function () {
      if (!state.playing) return;
      state.playing = false;
      setStatus("FRAME COMPLETE");
    };
  }

  function currentSample() {
    if (!state.samples) return 0;
    var elapsed = (performance.now() - state.startedAt) / 1000 * state.speed;
    return Math.min(state.samples.length, Math.floor(elapsed * SAMPLE_RATE));
  }

  function tick() {
    if (!state.playing || !state.samples || !state.freq) return;
    var idx = currentSample();
    var slant = Number($("k-rxslant").value) / 100;
    if (!state.rx || state.rx.slantPct !== slant) {
      state.rx = makeDecoder(state.freq, state.mode, slant);
    }
    advanceDecoder(state.rx, state.freq, idx);
    var decoded = decoderSnapshot(state.rx);
    state.decoded = decoded;
    paintCrt(decoded);
    if (idx > 512) {
      state.waterfall.push(fftBins(state.samples, Math.max(0, idx - 512)));
      if (state.waterfall.length > 180) state.waterfall.shift();
      paintWaterfall();
    }
    var hz = Math.round(state.freq[Math.min(state.freq.length - 1, idx)] || 0);
    var syncHit = false;
    var syncFrom = Math.max(0, idx - Math.round(SAMPLE_RATE * 0.02));
    for (var si = syncFrom; si < idx; si += 8) {
      if (Math.abs((state.freq[si] || 0) - 1200) < 55) { syncHit = true; break; }
    }
    if (syncHit) state.syncHoldUntil = performance.now() + 180;
    syncHit = syncHit || performance.now() < state.syncHoldUntil;
    $("freq-meter").textContent = String(hz);
    $("ro-freq").textContent = hz + " Hz";
    $("ro-line").textContent = String(decoded.lines).padStart(3, "0");
    $("ro-vis").textContent = decoded.vis == null ? "--" : String(decoded.vis);
    $("led-vis").className = "led" + (decoded.locked ? " on" : "");
    $("led-sync").className = "led" + (syncHit ? " warn" : "");
    if (state.playing && idx < state.samples.length) state.raf = requestAnimationFrame(tick);
    else if (idx >= state.samples.length) {
      state.playing = false;
      setStatus("FRAME COMPLETE");
      paintCrt(decodeProgressive(state.freq, state.mode, slant, state.freq.length));
    }
  }

  function downloadWav() {
    if (!state.samples) return;
    var n = state.samples.length;
    var buf = new ArrayBuffer(44 + n * 2);
    var v = new DataView(buf);
    function wstr(o, s) { for (var i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); }
    wstr(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); wstr(8, "WAVE"); wstr(12, "fmt ");
    v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
    v.setUint32(24, SAMPLE_RATE, true); v.setUint32(28, SAMPLE_RATE * 2, true);
    v.setUint16(32, 2, true); v.setUint16(34, 16, true); wstr(36, "data"); v.setUint32(40, n * 2, true);
    for (var i = 0; i < n; i++) {
      var s = Math.max(-1, Math.min(1, state.samples[i]));
      v.setInt16(44 + i * 2, Math.round(s * 32767), true);
    }
    var a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
    a.download = "sstv-crt.wav";
    a.click();
  }

  function downloadPng() {
    var a = document.createElement("a");
    a.href = crt.toDataURL("image/png");
    a.download = "sstv-crt.png";
    a.click();
  }

  function bind() {
    $("card-select").onchange = function () {
      state.card = this.value;
      loadCard(state.card).then(function (img) { state.image = img; setStatus("CARD LOADED"); paintCrt(null); });
    };
    $("mode-select").onchange = function () {
      state.mode = this.value;
      $("ro-mode").textContent = MODES[state.mode].name;
      $("ro-vis").textContent = "--";
      $("ro-line").textContent = "000";
    };
    $("theme-select").onchange = function () {
      state.theme = this.value;
      $("phosphor-name").textContent = this.options[this.selectedIndex].text.toUpperCase();
      paintCrt(state.decoded);
    };
    ["k-noise", "k-fade", "k-slant", "k-rxslant"].forEach(function (id) {
      $(id).oninput = function () {
        if (id === "k-noise") $("v-noise").textContent = this.value;
        if (id === "k-fade") $("v-fade").textContent = this.value;
        if (id === "k-slant") $("v-slant").textContent = (this.value / 100).toFixed(2) + "%";
        if (id === "k-rxslant") $("v-rxslant").textContent = (this.value / 100).toFixed(2) + "%";
      };
    });
    $("btn-tx").onclick = transmit;
    $("btn-stop").onclick = stopPlayback;
    $("btn-wav").onclick = downloadWav;
    $("btn-png").onclick = downloadPng;
    $("drop").onclick = function () { $("file").click(); };
    $("file").onchange = function () {
      if (this.files && this.files[0]) blobToImage(this.files[0]).then(function (img) { state.image = img; setStatus("FILE LOADED"); });
    };
    var drop = $("drop");
    drop.ondragover = function (e) { e.preventDefault(); drop.classList.add("hot"); };
    drop.ondragleave = function () { drop.classList.remove("hot"); };
    drop.ondrop = function (e) {
      e.preventDefault();
      drop.classList.remove("hot");
      if (e.dataTransfer.files[0]) blobToImage(e.dataTransfer.files[0]).then(function (img) { state.image = img; setStatus("FILE LOADED"); });
    };
    loadCard(state.card).then(function (img) { state.image = img; paintCrt(null); setStatus("STANDBY"); });
  }

  bind();
})();
