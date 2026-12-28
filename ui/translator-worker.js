// Kein "use strict": es würde auch für das angehängte bergamot.js gelten, das es nicht verträgt.
// Rechnet die Übersetzungen, abseits der Oberfläche. Steht vor `bergamot.js` im selben Worker.
// Nach translator-worker.js aus @browsermt/bergamot-translator 0.4.9 (MPL-2.0), stark gekürzt.
let giveBinary;
const binary = new Promise(done => { giveBinary = done; });
let started;
const running = new Promise(done => { started = done; });
const GEMM = {
  int8_prepare_a: 'int8PrepareAFallback', int8_prepare_b: 'int8PrepareBFallback',
  int8_prepare_b_from_transposed: 'int8PrepareBFromTransposedFallback',
  int8_prepare_b_from_quantized_transposed: 'int8PrepareBFromQuantizedTransposedFallback',
  int8_prepare_bias: 'int8PrepareBiasFallback', int8_multiply_and_add_bias: 'int8MultiplyAndAddBiasFallback',
  int8_select_columns_of_b: 'int8SelectColumnsOfBFallback',
};
var Module = {
  instantiateWasm(info, accept) {
    const wasm_gemm = Object.fromEntries(Object.entries(GEMM).map(([key, name]) => [key, (...args) => Module.asm[name](...args)]));
    binary.then(bytes => WebAssembly.instantiate(bytes, { ...info, wasm_gemm }))
      .then(({ instance }) => accept(instance), error => postMessage({ error: String(error) }));
    return {};
  },
  onRuntimeInitialized: () => started(),
};
const CONFIG = `beam-size: 1
normalize: 1.0
word-penalty: 0
cpu-threads: 0
gemm-precision: int8shiftAlphaAll
skip-cost: true
alignment: soft
quiet: true
quiet-translation: true
max-length-break: 128
mini-batch-words: 256
workspace: 16
max-length-factor: 2.0
`;
const models = new Map();
let service = null;
const aligned = (buffer, size) => {
  const memory = new Module.AlignedMemory(buffer.byteLength, size);
  memory.getByteArrayView().set(new Int8Array(buffer));
  return memory;
};
const translate = (pairs, texts) => {
  const input = new Module.VectorString();
  const options = new Module.VectorResponseOptions();
  for (const text of texts) { input.push_back(text); options.push_back({ alignment: false, html: true, qualityScores: false }); }
  const chain = pairs.map(p => models.get(p));
  const out = chain.length > 1 ? service.translateViaPivoting(...chain, input, options) : service.translate(...chain, input, options);
  const result = texts.map((_, i) => out.get(i).getTranslatedText());
  for (const o of [input, options, out]) o.delete();
  return result;
};
let line = Promise.resolve();
onmessage = ({ data }) => {
  line = line.then(async () => {
    if (data.wasm) { giveBinary(data.wasm); return; }
    await running;
    if (data.model) {
      const vocabs = new Module.AlignedMemoryList();
      vocabs.push_back(aligned(data.vocab, 64));
      models.set(data.pair, new Module.TranslationModel(CONFIG, aligned(data.model, 256), aligned(data.lex, 64), vocabs, null));
      return;
    }
    service ??= new Module.BlockingService({ cacheSize: 0 });
    let texts = null;
    try { texts = translate(data.pairs, data.texts); } catch {
      // Ein Absatz, an dem es scheitert, soll die übrigen nicht mitreißen.
      texts = data.texts.map(t => { try { return translate(data.pairs, [t])[0]; } catch { return null; } });
    }
    postMessage({ job: data.job, texts });
  }).catch(error => postMessage({ job: data.job, error: String(error) }));
};
