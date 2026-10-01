import { audio } from '@kit.AudioKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { asrFeedPcm } from 'libambient_napi.so';

/**
 * Live microphone capture: 16 kHz mono PCM16, streamed into the Rust
 * ASR engine as fixed chunks. The engine emits tokens as speech is
 * recognized; this source never translates (that's the pipeline's
 * job above the capture).
 */
export class MicSource {
  private capturer?: audio.AudioCapturer;
  private running = false;
  private readCount = 0;
  private totalFed = 0;
  private stopped: Promise<void> = Promise.resolve();

  start(onTokens: (newTokens: number) => void, onError: (msg: string) => void): void {
    if (this.running) {
      return;
    }
    this.running = true;
    const opts: audio.AudioCapturerOptions = {
      streamInfo: {
        samplingRate: audio.AudioSamplingRate.SAMPLE_RATE_16000,
        channels: audio.AudioChannel.CHANNEL_1,
        sampleFormat: audio.AudioSampleFormat.SAMPLE_FORMAT_S16LE,
        encodingType: audio.AudioEncodingType.ENCODING_TYPE_RAW,
      },
      capturerInfo: {
        source: audio.SourceType.SOURCE_TYPE_MIC,
        capturerFlags: 0,
      },
    };
    audio.createAudioCapturer(opts).then((c: audio.AudioCapturer) => {
      this.capturer = c;
      hilog.info(0x0000, 'AmbientTag', 'mic: capturer created, starting');
      c.start().then(() => {
        hilog.info(0x0000, 'AmbientTag', 'mic: started, entering loop');
        this.readLoopInternal(c, onTokens, onError);
      }).catch((e: BusinessError) => {
        hilog.error(0x0000, 'AmbientTag', 'mic: start failed %{public}s', e.message ?? '');
        onError(`start: ${e.message ?? ''}`);
      });
    }).catch((e: BusinessError) => {
      this.running = false;
      onError(`capturer: ${e.message ?? ''}`);
    });
  }

  private readLoopInternal(c: audio.AudioCapturer,
    onTokens: (newTokens: number) => void,
    onError: (msg: string) => void): void {
    {
      // 640 samples = 40 ms per read; the engine consumes whenever a
      // full 45-frame window (720 ms) becomes ready.
      const bufSize = 640;
      const readLoop = (): void => {
        if (!this.running) {
          return;
        }
        // CALLBACK form: the promise form of read() never settles on
        // this API level (observed: loop entered, zero callbacks).
        c.read(bufSize, true, (err: BusinessError, data: ArrayBuffer) => {
          if (err.code !== 0 || !this.running) {
            this.running = false;
            return;
          }
          this.totalFed += data.byteLength;
          this.readCount += 1;
          if (this.readCount % 25 === 0) {
            hilog.info(0x0000, 'AmbientTag', 'mic: reads=%{public}d bytes=%{public}d', this.readCount, this.totalFed);
          }
          if (data.byteLength > 0) {
            try {
              const k = asrFeedPcm(data);
              if (k > 0) {
                onTokens(k);
              }
            } catch (e2) {
              const be = e2 as BusinessError;
              onError(be.message ?? 'asr feed failed');
              this.running = false;
              return;
            }
          }
          setTimeout(readLoop, 0);
        });
      };
      readLoop();
    }
  }

  stop(): void {
    this.running = false;
    try {
      this.capturer?.stop();
      this.capturer?.release();
    } catch {
      // release race on shutdown is benign
    }
    this.capturer = undefined;
  }

  get active(): boolean {
    return this.running;
  }
}
