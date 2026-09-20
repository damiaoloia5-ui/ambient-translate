// Portable OCR provider: PP-OCRv4 mobile (det+rec) ONNX via ONNX
// Runtime 1.22.0 (MIT). Weights provenance + SHA256 recorded in
// models/manifests/ppocr-en-mobile-ocr.json (Apache-2.0 upstream,
// verified before download per license-first rule).
//
// Pipeline: DBNet detection (simplified axis-aligned box postprocess —
// documented deviation from polygon unclip) -> CRNN recognition with
// CTC decode (blank=0, 1..95=en_dict, 96=space).

using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using Microsoft.ML.OnnxRuntime;
using Microsoft.ML.OnnxRuntime.Tensors;

namespace AmbientTranslate.Windows.Screen.Ocr;

public sealed class PaddleOnnxOcrProvider : IOcrProvider, IDisposable
{
    public string Name => "PP-OCRv4-mobile-onnx (ORT 1.22.0)";
    public string LicenseStatus =>
        "APPROVED (weights Apache-2.0 PaddleOCR via RapidAI conversion; runtime MIT; manifest ppocr-en-mobile-ocr.json)";

    private const int DetMaxSide = 960;
    private const float DetProbThreshold = 0.3f;
    private const int RecHeight = 48;
    private const int RecClasses = 97;

    private static readonly float[] DetMean = { 0.485f, 0.456f, 0.406f };
    private static readonly float[] DetStd = { 0.229f, 0.224f, 0.225f };

    private readonly InferenceSession _det;
    private readonly InferenceSession _rec;
    private readonly string[] _characters; // index 0 unused (blank)
    private bool _disposed;

    public PaddleOnnxOcrProvider(string modelDir)
    {
        var detPath = System.IO.Path.Combine(modelDir, "ch_PP-OCRv4_det_mobile.onnx");
        var recPath = System.IO.Path.Combine(modelDir, "en_PP-OCRv4_rec_mobile.onnx");
        var dictPath = System.IO.Path.Combine(modelDir, "en_dict.txt");
        _det = new InferenceSession(detPath);
        _rec = new InferenceSession(recPath);

        // Class layout: [blank] + dict lines + [space].
        var dictLines = System.IO.File.ReadAllLines(dictPath);
        _characters = new string[RecClasses];
        _characters[0] = ""; // blank
        for (var i = 0; i < dictLines.Length && i + 1 < RecClasses - 1; i++)
            _characters[i + 1] = dictLines[i];
        _characters[RecClasses - 1] = " ";
    }

    public Task<OcrResult> RecognizeAsync(Bitmap bitmap) => Task.Run(() => Recognize(bitmap));

    private OcrResult Recognize(Bitmap bitmap)
    {
        var sw = Stopwatch.StartNew();
        try
        {
            var regions = Detect(bitmap);
            var words = new List<OcrWord>();
            foreach (var (rect, _) in regions.Take(64))
            {
                // Unclip equivalent: DB threshold boxes hug the x-height
                // and cut ascenders/descenders — real screen captures
                // (DPI-scaled, anti-aliased) need generous padding.
                var padX = Math.Max(3.0, rect.Width * 0.15);
                var padY = Math.Max(4.0, rect.Height * 0.55);
                var expanded = RectangleF.Inflate(rect, (float)padX, (float)padY);
                var crop = Crop(bitmap, expanded);
                if (crop.Width < 4 || crop.Height < 4) continue;
                var (text, conf) = RecognizeLine(crop);
                if (!string.IsNullOrWhiteSpace(text))
                    words.Add(new OcrWord(text, conf,
                        rect.X, rect.Y, rect.Width, rect.Height));
            }
            // Reading order: cluster into lines by vertical overlap, then
            // lines top-to-bottom, words left-to-right. Raw Y ordering
            // scrambles same-line words whose boxes differ by sub-pixel Y.
            words.Sort((a, b) => Math.Sign(a.X - b.X));
            words.Sort((a, b) =>
            {
                var aMid = a.Y + a.Height / 2;
                var bMid = b.Y + b.Height / 2;
                var tolerance = Math.Max(a.Height, b.Height) * 0.6;
                if (Math.Abs(aMid - bMid) > tolerance)
                    return Math.Sign(aMid - bMid);
                return Math.Sign(a.X - b.X);
            });
            sw.Stop();
            return new OcrResult(true, words, sw.ElapsedMilliseconds, null, Name);
        }
        catch (Exception e)
        {
            sw.Stop();
            return new OcrResult(false, Array.Empty<OcrWord>(), sw.ElapsedMilliseconds,
                e.Message, Name);
        }
    }

    // ------------------------------------------------------------------
    // Detection: DBNet prob map -> threshold -> connected components ->
    // axis-aligned rects mapped back to source coordinates.
    // ------------------------------------------------------------------

    private List<(RectangleF Rect, float Score)> Detect(Bitmap src)
    {
        var (w, h) = FitWithin(src.Width, src.Height, DetMaxSide);
        using var resized = new Bitmap(src, w, h);
        var pixels = ReadBgr24(resized, out var stride);

        var input = new DenseTensor<float>(new[] { 1, 3, h, w });
        for (var y = 0; y < h; y++)
        for (var x = 0; x < w; x++)
        {
            var o = y * stride + x * 3;
            var b = pixels[o] / 255f;
            var g = pixels[o + 1] / 255f;
            var r = pixels[o + 2] / 255f;
            input[0, 0, y, x] = (r - DetMean[0]) / DetStd[0];
            input[0, 1, y, x] = (g - DetMean[1]) / DetStd[1];
            input[0, 2, y, x] = (b - DetMean[2]) / DetStd[2];
        }

        using var results = _det.Run(new[]
        {
            NamedOnnxValue.CreateFromTensor("x", input),
        });
        var prob = results.First().AsTensor<float>().ToArray(); // [1,1,h,w]

        var visited = new bool[w * h];
        var rects = new List<(RectangleF, float)>();
        var sx = src.Width / (float)w;
        var sy = src.Height / (float)h;

        for (var y = 0; y < h; y++)
        for (var x = 0; x < w; x++)
        {
            var i = y * w + x;
            if (visited[i] || prob[i] < DetProbThreshold) continue;

            // Flood fill the component, tracking bounds + score sum.
            var stack = new Stack<int>();
            stack.Push(i);
            visited[i] = true;
            var minX = x; var maxX = x; var minY = y; var maxY = y;
            var sum = 0f; var count = 0;
            while (stack.Count > 0)
            {
                var p = stack.Pop();
                var px = p % w; var py = p / w;
                sum += prob[p]; count++;
                if (px < minX) minX = px;
                if (px > maxX) maxX = px;
                if (py < minY) minY = py;
                if (py > maxY) maxY = py;
                foreach (var (dx, dy) in Neighborhood4)
                {
                    var nx = px + dx; var ny = py + dy;
                    if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue;
                    var ni = ny * w + nx;
                    if (!visited[ni] && prob[ni] >= DetProbThreshold)
                    {
                        visited[ni] = true;
                        stack.Push(ni);
                    }
                }
            }

            var bw = maxX - minX + 1;
            var bh = maxY - minY + 1;
            if (bw < 3 || bh < 3 || bw * bh < 30) continue;
            rects.Add((new RectangleF(
                minX * sx, minY * sy, bw * sx, bh * sy), sum / count));
        }

        return rects;
    }

    private static readonly (int, int)[] Neighborhood4 =
        { (1, 0), (-1, 0), (0, 1), (0, -1) };

    // ------------------------------------------------------------------
    // Recognition: CRNN + CTC decode.
    // ------------------------------------------------------------------

    private (string Text, double Confidence) RecognizeLine(Bitmap crop)
    {
        // Aspect-preserving resize: the rec ONNX input width is dynamic,
        // so keep the natural ratio (squashing wide lines destroys
        // recognition). Cap only as a memory bound (PP-OCR convention).
        var targetW = Math.Clamp(
            (int)Math.Round((double)crop.Width / crop.Height * RecHeight), 16, 2304);
        using var resized = new Bitmap(crop, targetW, RecHeight);
        var pixels = ReadBgr24(resized, out var stride);

        var input = new DenseTensor<float>(new[] { 1, 3, RecHeight, targetW });
        for (var y = 0; y < RecHeight; y++)
        for (var x = 0; x < targetW; x++)
        {
            var o = y * stride + x * 3;
            var b = pixels[o] / 255f;
            var g = pixels[o + 1] / 255f;
            var r = pixels[o + 2] / 255f;
            input[0, 0, y, x] = (r - 0.5f) / 0.5f;
            input[0, 1, y, x] = (g - 0.5f) / 0.5f;
            input[0, 2, y, x] = (b - 0.5f) / 0.5f;
        }

        using var results = _rec.Run(new[]
        {
            NamedOnnxValue.CreateFromTensor("x", input),
        });
        var logits = results.First().AsTensor<float>();
        var tLen = logits.Dimensions[1];

        var sb = new System.Text.StringBuilder();
        var probSum = 0.0;
        var frames = 0;
        var prev = 0;
        for (var t = 0; t < tLen; t++)
        {
            var best = 0;
            var bestV = float.MinValue;
            for (var c = 0; c < RecClasses; c++)
            {
                var v = logits[0, t, c];
                if (v > bestV) { bestV = v; best = c; }
            }
            if (best != 0)
            {
                probSum += bestV;
                frames++;
                if (best != prev) sb.Append(_characters[best]);
            }
            prev = best;
        }
        return (sb.ToString().Trim(), frames > 0 ? probSum / frames : 0.0);
    }

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    private static (int W, int H) FitWithin(int w, int h, int maxSide)
    {
        // The DBNet backbone downsamples 32x, so input dims must be
        // multiples of 32 — but ROUND up, never floor: flooring short
        // images truncates and cuts text rows in half.
        var scale = Math.Min(1.0, maxSide / (double)Math.Max(w, h));
        var nw = (int)Math.Ceiling(w * scale / 32.0) * 32;
        var nh = (int)Math.Ceiling(h * scale / 32.0) * 32;
        return (Math.Max(32, nw), Math.Max(32, nh));
    }

    private static byte[] ReadBgr24(Bitmap bmp, out int stride)
    {
        var data = bmp.LockBits(
            new Rectangle(0, 0, bmp.Width, bmp.Height),
            ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
        stride = data.Stride;
        var buf = new byte[data.Stride * data.Height];
        System.Runtime.InteropServices.Marshal.Copy(data.Scan0, buf, 0, buf.Length);
        bmp.UnlockBits(data);
        return buf;
    }

    private static Bitmap Crop(Bitmap src, RectangleF r)
    {
        var rect = Rectangle.Truncate(r);
        rect.Intersect(new Rectangle(0, 0, src.Width, src.Height));
        if (rect.Width <= 0 || rect.Height <= 0)
            return new Bitmap(1, 1);
        return src.Clone(rect, src.PixelFormat);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _det.Dispose();
        _rec.Dispose();
    }
}
