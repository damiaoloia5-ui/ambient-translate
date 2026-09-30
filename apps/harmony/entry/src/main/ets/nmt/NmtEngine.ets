import { mindSporeLite } from '@kit.MindSporeLiteKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { fileIo } from '@kit.CoreFileKit';
import { util } from '@kit.ArkTS';
import { BusinessError } from '@kit.BasicServicesKit';

const TAG = 'AmbientNmt';
const MAX_LEN = 256; // decoder .ms was pinned to [1,256] at conversion
const MAX_DECODER_STEPS = 128;
const MARIAN_EOS = 0; // </s>
const MARIAN_DECODE_START = 65000; // pad = decoder_start_token_id

/**
 * On-device opus-mt-en-zh via MindSpore Lite (fp32 mindir converted
 * from the optimum ONNX export; see tools/harmony + P1C notes).
 * Protocol mirrors Android OnnxNmtEngine: pieces -> vocab.json ids,
 * EOS=0 appended, greedy cache-free decoder re-feeding the growing
 * prefix, detokenize via the reverse vocab map (▁ -> space).
 *
 * The decoder mindir was graph-surgered (IsNaN->Equal; Range-derived
 * positions and GatherND mask expansion replaced by direct inputs),
 * so every step pads to MAX_LEN and supplies precomputed boolean
 * mask conditions.
 */
export class NmtEngine {
  private encModel?: mindSporeLite.Model;
  private decModel?: mindSporeLite.Model;
  private pieceToVocab: Map<string, number> = new Map();
  private vocabToPiece: string[] = [];
  private spmLoad: (path: string) => number;
  private spmEncodePieces: (h: number, t: string, u: boolean) => Array<string>;
  ready = false;

  constructor(
    spmLoad: (path: string) => number,
    spmEncodePieces: (h: number, t: string, u: boolean) => Array<string>,
  ) {
    this.spmLoad = spmLoad;
    this.spmEncodePieces = spmEncodePieces;
  }

  async initialize(filesDir: string): Promise<void> {
    // tiny-add canary: isolates MSL-runtime predict health from the
    // big NMT graphs (deadlock diagnosis, P1C).
    try {
      const tiny = await mindSporeLite.loadModelFromFile(`${filesDir}/tiny_add.ms`);
      const tin: mindSporeLite.MSTensor[] = tiny.getInputs() as mindSporeLite.MSTensor[];
      const fa = new Float32Array([1, 2, 3, 4]);
      const fb = new Float32Array([10, 20, 30, 40]);
      tin[0].setData(fa.buffer);
      tin[1].setData(fb.buffer);
      const tout: mindSporeLite.MSTensor[] = await this.predictCb(tiny, tin);
      const tv = new Float32Array(tout[0].getData());
      hilog.info(0x0000, TAG, 'TINY_ADD predict ok: %{public}f %{public}f', tv[0], tv[3]);
    } catch (err) {
      const e = err as BusinessError;
      hilog.error(0x0000, TAG, 'TINY_ADD failed: %{public}s', e.message ?? '');
    }
    // Diagnosing the predict hang: threadNum 1 disables the MSL
    // worker pool (hypothesis: pool deadlock under the qemu x86
    // emulator), NO_AFFINITIES avoids core-binding syscalls.
    const cpuDev: mindSporeLite.CpuDevice = {
      threadNum: 1,
      threadAffinityMode: mindSporeLite.ThreadAffinityMode.NO_AFFINITIES,
    };
    const ctx: mindSporeLite.Context = {
      target: ['cpu'],
      cpu: cpuDev,
    };
    // DIAG: load WITHOUT context (the tiny canary that works also has none)
    this.encModel = await mindSporeLite.loadModelFromFile(`${filesDir}/nmt_enc.ms`);
    // ---- multi-op small-model probes (complexity bisect) ----
    await this.probeModel(`${filesDir}/zf_joiner.ms`);
    await this.probeModel(`${filesDir}/zf_decoder.ms`);
    // ---- ENCODER-ONLY predict probe (hang diagnosis) ----
    try {
      const ein: mindSporeLite.MSTensor[] = this.encModel.getInputs() as mindSporeLite.MSTensor[];
      const ia = new Int32Array(MAX_LEN);
      const im = new Int32Array(MAX_LEN);
      im[0] = 1;
      ein[0].setData(ia.buffer);
      ein[1].setData(im.buffer);
      const t0 = Date.now();
      const eout: mindSporeLite.MSTensor[] = await this.predictCb(this.encModel, ein);
      hilog.info(0x0000, TAG, 'ENC_ONLY predict ok %{public}dms outs=%{public}d', Date.now() - t0, eout.length);
    } catch (err) {
      const e = err as BusinessError;
      hilog.error(0x0000, TAG, 'ENC_ONLY failed: %{public}s', e.message ?? '');
    }
    this.decModel = await mindSporeLite.loadModelFromFile(`${filesDir}/nmt_dec.ms`, ctx);
    // vocab.json is small enough to parse directly.
    const vocabJson = this.readText(`${filesDir}/vocab.json`);
    const vocab: Record<string, number> = JSON.parse(vocabJson);
    let idMax = -1;
    const keys = Object.keys(vocab);
    for (const k of keys) {
      this.pieceToVocab.set(k, vocab[k]);
      if (vocab[k] > idMax) {
        idMax = vocab[k];
      }
    }
    this.vocabToPiece = new Array<string>(idMax + 1).fill('<unk>');
    this.pieceToVocab.forEach((id, piece) => {
      this.vocabToPiece[id] = piece;
    });
    this.ready = true;
    hilog.info(0x0000, TAG, 'NMT ready, vocab=%{public}d', this.pieceToVocab.size);
  }

  private readText(path: string): string {
    const file = fileIo.openSync(path, fileIo.OpenMode.READ_ONLY);
    const stat = fileIo.statSync(path);
    const buf = new ArrayBuffer(stat.size);
    fileIo.readSync(file.fd, buf);
    fileIo.closeSync(file);
    return new util.TextDecoder('utf-8').decodeToString(new Uint8Array(buf));
  }

  /** Dummy-load + predict ANY .ms (zeros per input dtype) for the
   * complexity bisect; logs ok/fail per model. */
  private async probeModel(path: string): Promise<void> {
    try {
      const m = await mindSporeLite.loadModelFromFile(path);
      const ins: mindSporeLite.MSTensor[] = m.getInputs() as mindSporeLite.MSTensor[];
      const metas: string[] = [];
      for (const t of ins) {
        metas.push(t.name + ':' + (t.dtype as number) + ':' + (t.elementNum as number));
        const n: number = t.elementNum as number;
        const dt: number = t.dtype as number;
        if (dt === 30) { // FLOAT32
          t.setData(new Float32Array(n).buffer);
        } else if (dt === 34) { // INT32
          t.setData(new Int32Array(n).buffer);
        } else if (dt === 36) { // INT64 approx: two int32 per element
          t.setData(new Int32Array(n * 2).buffer);
        } else { // default: byte-size fill
          t.setData(new Uint8Array((t.dataSize as number)).buffer);
        }
      }
      const t0 = Date.now();
      const outs = await this.predictCb(m, ins);
      hilog.info(0x0000, TAG, 'PROBE ok %{public}s %{public}dms outs=%{public}d', path, Date.now() - t0, outs.length);
    } catch (err) {
      const e = err as BusinessError;
      hilog.error(0x0000, TAG, 'PROBE failed %{public}s: %{public}s', path, e.message ?? '');
    }
  }

  /** Callback-form predict (the Promise form deadlocks on this
   * runtime; the OHOS samples use the callback API). */
  private predictCb(model: mindSporeLite.Model, inputs: mindSporeLite.MSTensor[]): Promise<mindSporeLite.MSTensor[]> {
    return new Promise<mindSporeLite.MSTensor[]>((resolve, reject) => {
      model.predict(inputs, (outs: mindSporeLite.MSTensor[]) => {
        resolve(outs);
      });
    });
  }

  /** Translate one English text; empty string on failure. */
  async translate(text: string, spmHandle: number): Promise<string> {
    if (!this.ready) {
      return '';
    }
    const pieces = this.spmEncodePieces(spmHandle, text, false);
    if (pieces.length === 0 || pieces.length + 1 > MAX_LEN) {
      return '';
    }
    const unk = this.pieceToVocab.get('<unk>') ?? 1;
    const srcIds: number[] = pieces.map(p => this.pieceToVocab.get(p) ?? unk);
    srcIds.push(MARIAN_EOS);
    const n = srcIds.length;

    // ---- encoder (dynamic .ms: feed exact length) ----
    if (this.encModel === undefined || this.decModel === undefined) {
      return '';
    }
    const enc: mindSporeLite.Model = this.encModel as mindSporeLite.Model;
    const inputs: mindSporeLite.MSTensor[] = enc.getInputs() as mindSporeLite.MSTensor[];
    const names: string[] = [];
    for (const t of inputs) {
      names.push(t.name);
    }
hilog.info(0x0000, TAG, 'enc inputs: %{public}s', JSON.stringify(names));
    for (const t of inputs) {
      hilog.info(0x0000, TAG, 'tensor %{public}s shape=%{public}s dtype=%{public}d elem=%{public}d size=%{public}d',
        t.name, JSON.stringify(t.shape), t.dtype as number, t.elementNum as number, t.dataSize as number);
    }
    // encoder .ms is pinned [1,256]: pad ids with 0 and mask with 0
    // (int32 — the converter lowered the int64 id tensors).
    const idsBuf = new Int32Array(MAX_LEN);
    const maskBuf = new Int32Array(MAX_LEN);
    for (let i = 0; i < n; i++) {
      idsBuf[i] = srcIds[i];
      maskBuf[i] = 1;
    }
    const idT: mindSporeLite.MSTensor = (inputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'input_ids') ?? inputs[0]) as mindSporeLite.MSTensor;
    const maskT: mindSporeLite.MSTensor = (inputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'attention_mask') ?? inputs[1]) as mindSporeLite.MSTensor;
    idT.setData(idsBuf.buffer);
    maskT.setData(maskBuf.buffer);
    const encOut: mindSporeLite.MSTensor[] = await this.predictCb(enc, [idT, maskT]);
    hilog.info(0x0000, TAG, 'enc predict ok, outs=%{public}d', encOut.length);
    const hiddenF32 = new Float32Array(encOut[0].getData());
    const shape0: number[] = encOut[0].shape as number[];
    const dim: number = shape0[shape0.length - 1];

    // ---- decoder greedy loop (padded to MAX_LEN, mask conds) ----
    const dec: mindSporeLite.Model = this.decModel as mindSporeLite.Model;
    const dInputs: mindSporeLite.MSTensor[] = dec.getInputs() as mindSporeLite.MSTensor[];
    const dNames: string[] = [];
    for (const t of dInputs) {
      dNames.push(t.name);
    }
    hilog.info(0x0000, TAG, 'dec inputs: %{public}s', JSON.stringify(dNames));
    const dIdsT: mindSporeLite.MSTensor = (dInputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'decoder_input_ids') ?? dInputs[0]) as mindSporeLite.MSTensor;
    const posT: mindSporeLite.MSTensor = (dInputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'arange_in') ?? dInputs[1]) as mindSporeLite.MSTensor;
    const selfT: mindSporeLite.MSTensor = (dInputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'self_mask_cond') ?? dInputs[2]) as mindSporeLite.MSTensor;
    const crossT: mindSporeLite.MSTensor = (dInputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'cross_mask_cond') ?? dInputs[3]) as mindSporeLite.MSTensor;
    const hiddenT: mindSporeLite.MSTensor = (dInputs.find((t: mindSporeLite.MSTensor): boolean => t.name === 'encoder_hidden_states') ?? dInputs[4]) as mindSporeLite.MSTensor;

    // arange_in: positions 0..255
    const pos = new Int32Array(MAX_LEN);
    for (let i = 0; i < MAX_LEN; i++) {
      pos[i] = i;
    }
    posT.setData(pos.buffer);

    // encoder hidden padded to [1, 256, dim]
    const hiddenPadded = new Float32Array(MAX_LEN * dim);
    hiddenPadded.set(hiddenF32.subarray(0, n * dim), 0);
    hiddenT.setData(hiddenPadded.buffer);

    // cross_mask_cond[q][k] = k < n
    const cross = new Uint8Array(MAX_LEN * MAX_LEN);
    for (let q = 0; q < MAX_LEN; q++) {
      for (let k = 0; k < n; k++) {
        cross[q * MAX_LEN + k] = 1;
      }
    }
    crossT.setData(cross.buffer);

    const generated: number[] = [MARIAN_DECODE_START];
    const dIds = new Int32Array(MAX_LEN);
    for (let step = 0; step < MAX_DECODER_STEPS; step++) {
      const len = generated.length;
      if (len >= MAX_LEN) {
        break;
      }
      dIds.fill(0);
      for (let i = 0; i < len; i++) {
        dIds[i] = generated[i];
      }
      dIdsT.setData(dIds.buffer);
      // self_mask_cond[q][k] = (k <= q) && (k < len)
      const selfCond = new Uint8Array(MAX_LEN * MAX_LEN);
      for (let q = 0; q < len; q++) {
        for (let k = 0; k <= q && k < len; k++) {
          selfCond[q * MAX_LEN + k] = 1;
        }
      }
      selfT.setData(selfCond.buffer);

      const out: mindSporeLite.MSTensor[] = await this.predictCb(dec, [dIdsT, posT, selfT, crossT, hiddenT]);
      hilog.info(0x0000, TAG, 'dec step ok, outs=%{public}d', out.length);
      const logits = new Float32Array(out[0].getData());
      const outShape: number[] = out[0].shape as number[];
      const vocabSize: number = outShape[outShape.length - 1];
      const lastBase = (len - 1) * vocabSize;
      let best = 0;
      let bestV = -3.4e38;
      for (let c = 0; c < vocabSize; c++) {
        const v = logits[lastBase + c];
        if (v > bestV) {
          bestV = v;
          best = c;
        }
      }
      if (best === MARIAN_EOS) {
        break;
      }
      generated.push(best);
    }

    // Detokenize: vocab ids -> pieces -> text (▁ -> space).
    let decoded = '';
    for (let i = 1; i < generated.length; i++) {
      decoded += this.vocabToPiece[generated[i]] ?? '<unk>';
    }
    return decoded.replace(/▁/g, ' ').replace(/<\/s>/g, '').replace(/<pad>/g, '').trim();
  }
}
