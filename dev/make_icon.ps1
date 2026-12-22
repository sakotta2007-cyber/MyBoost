# Generates MyBoost logo assets from assets\logo_src.jpg:
#   assets\logo.png       512x512 master (transparent background)
#   assets\icon_256.png   256x256 preview (transparent)
#   assets\myboost.ico    multi-size icon for the shortcut (16..256, PNG-compressed)
#   assets\icon_64.rgba   64x64 raw RGBA for the window/taskbar icon (eframe IconData)
#   assets\logo_128.rgba  128x128 raw RGBA for the in-app logo texture (title bar, sidebar)
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'
$assets = 'C:\Programki\MyBoost\assets'
$src = Join-Path $assets 'logo_src.jpg'
if (-not (Test-Path $src)) { throw "Source logo not found: $src" }

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class MyBoostLogo {
    // Removes the dark JPEG background and returns a tightly cropped ARGB bitmap of the mark.
    static Bitmap ExtractMark(string src) {
        using (var img = new Bitmap(src)) {
            int w = img.Width, h = img.Height;
            var rect = new Rectangle(0, 0, w, h);
            var data = img.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
            int stride = data.Stride;
            byte[] buf = new byte[stride * h];
            Marshal.Copy(data.Scan0, buf, 0, buf.Length);
            img.UnlockBits(data);

            byte[] rgba = new byte[w * h * 4];
            int minX = w, minY = h, maxX = -1, maxY = -1;
            const float bgR = 18f, bgG = 18f, bgB = 24f;
            for (int y = 0; y < h; y++) {
                int row = y * stride;
                for (int x = 0; x < w; x++) {
                    int i = row + x * 3;
                    float b = buf[i];
                    float g = buf[i + 1];
                    float r = buf[i + 2];
                    // Background is ~ (18,18,24); the mark is vivid blue (B up to 255).
                    float a = (b - 48f) / (190f - 48f);
                    if (a < 0f) a = 0f;
                    if (a > 1f) a = 1f;
                    int o = (y * w + x) * 4;
                    if (a < 0.04f) {
                        rgba[o] = 0; rgba[o + 1] = 0; rgba[o + 2] = 0; rgba[o + 3] = 0;
                        continue;
                    }
                    // Un-blend the background from anti-aliased edge pixels.
                    float cr = (r - bgR * (1f - a)) / a;
                    float cg = (g - bgG * (1f - a)) / a;
                    float cb = (b - bgB * (1f - a)) / a;
                    rgba[o] = Clamp8(cb);
                    rgba[o + 1] = Clamp8(cg);
                    rgba[o + 2] = Clamp8(cr);
                    rgba[o + 3] = (byte)Math.Round(a * 255f);
                    if (a >= 0.3f) {
                        if (x < minX) minX = x;
                        if (x > maxX) maxX = x;
                        if (y < minY) minY = y;
                        if (y > maxY) maxY = y;
                    }
                }
            }
            if (maxX < minX) throw new Exception("Logo mark not found in source image");
            int cw = maxX - minX + 1, ch = maxY - minY + 1;
            var crop = new Bitmap(cw, ch, PixelFormat.Format32bppArgb);
            var cd = crop.LockBits(new Rectangle(0, 0, cw, ch), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
            byte[] outBuf = new byte[cd.Stride * ch];
            for (int y = 0; y < ch; y++) {
                for (int x = 0; x < cw; x++) {
                    int si = ((minY + y) * w + (minX + x)) * 4;
                    int di = y * cd.Stride + x * 4;
                    outBuf[di] = rgba[si];         // B
                    outBuf[di + 1] = rgba[si + 1]; // G
                    outBuf[di + 2] = rgba[si + 2]; // R
                    outBuf[di + 3] = rgba[si + 3]; // A
                }
            }
            Marshal.Copy(outBuf, 0, cd.Scan0, outBuf.Length);
            crop.UnlockBits(cd);
            return crop;
        }
    }

    static byte Clamp8(float v) {
        if (v < 0f) return 0;
        if (v > 255f) return 255;
        return (byte)Math.Round(v);
    }

    // Draws a square ARGB bitmap of the given size with the mark centered (padding = pad fraction of size).
    static Bitmap RenderSquare(Bitmap mark, int size, float pad) {
        var bmp = new Bitmap(size, size, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) {
            g.Clear(Color.Transparent);
            g.CompositingMode = CompositingMode.SourceOver;
            g.CompositingQuality = CompositingQuality.HighQuality;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.SmoothingMode = SmoothingMode.HighQuality;
            float avail = size * (1f - 2f * pad);
            float scale = Math.Min(avail / mark.Width, avail / mark.Height);
            float dw = mark.Width * scale, dh = mark.Height * scale;
            float dx = (size - dw) / 2f, dy = (size - dh) / 2f;
            g.DrawImage(mark, new RectangleF(dx, dy, dw, dh));
        }
        return bmp;
    }

    public static void Build(string srcPath, string assetsDir) {
        using (var mark = ExtractMark(srcPath)) {
            // Master 512x512 with ~7% padding (mark occupies ~86% of the canvas).
            using (var master = RenderSquare(mark, 512, 0.07f)) {
                master.Save(System.IO.Path.Combine(assetsDir, "logo.png"), ImageFormat.Png);
                using (var icon256 = RenderSquare(master, 256, 0f)) {
                    icon256.Save(System.IO.Path.Combine(assetsDir, "icon_256.png"), ImageFormat.Png);
                }
                using (var raw64 = RenderSquare(master, 64, 0f)) {
                    WriteRgba(raw64, System.IO.Path.Combine(assetsDir, "icon_64.rgba"));
                }
                using (var raw128 = RenderSquare(master, 128, 0f)) {
                    WriteRgba(raw128, System.IO.Path.Combine(assetsDir, "logo_128.rgba"));
                }
            }
            int[] sizes = new int[] { 16, 24, 32, 48, 64, 128, 256 };
            var pngs = new System.Collections.Generic.List<byte[]>();
            foreach (int s in sizes) {
                using (var b = RenderSquare(mark, s, 0.07f)) {
                    using (var ms = new System.IO.MemoryStream()) {
                        b.Save(ms, ImageFormat.Png);
                        pngs.Add(ms.ToArray());
                    }
                }
            }
            using (var ico = new System.IO.MemoryStream())
            using (var bw = new System.IO.BinaryWriter(ico)) {
                bw.Write((ushort)0); bw.Write((ushort)1); bw.Write((ushort)sizes.Length);
                int offset = 6 + 16 * sizes.Length;
                for (int i = 0; i < sizes.Length; i++) {
                    int s = sizes[i];
                    bw.Write((byte)(s >= 256 ? 0 : s));
                    bw.Write((byte)(s >= 256 ? 0 : s));
                    bw.Write((byte)0); bw.Write((byte)0);
                    bw.Write((ushort)1); bw.Write((ushort)32);
                    bw.Write((uint)pngs[i].Length);
                    bw.Write((uint)offset);
                    offset += pngs[i].Length;
                }
                foreach (var p in pngs) bw.Write(p);
                bw.Flush();
                System.IO.File.WriteAllBytes(System.IO.Path.Combine(assetsDir, "myboost.ico"), ico.ToArray());
            }
        }
    }

    static void WriteRgba(Bitmap b, string path) {
        int size = b.Width;
        var rect = new Rectangle(0, 0, size, size);
        var data = b.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        byte[] buf = new byte[data.Stride * size];
        Marshal.Copy(data.Scan0, buf, 0, buf.Length);
        b.UnlockBits(data);
        byte[] rgba = new byte[size * size * 4];
        for (int y = 0; y < size; y++) {
            for (int x = 0; x < size; x++) {
                int si = y * data.Stride + x * 4;
                int di = (y * size + x) * 4;
                rgba[di] = buf[si + 2];     // R
                rgba[di + 1] = buf[si + 1]; // G
                rgba[di + 2] = buf[si];     // B
                rgba[di + 3] = buf[si + 3]; // A
            }
        }
        System.IO.File.WriteAllBytes(path, rgba);
    }
}
"@

[MyBoostLogo]::Build($src, $assets)
foreach ($n in 'logo.png','icon_256.png','icon_64.rgba','logo_128.rgba','myboost.ico') {
    $f = Get-Item (Join-Path $assets $n)
    "{0}: {1} bytes" -f $n, $f.Length
}
