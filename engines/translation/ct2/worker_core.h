// Shared translation core for the worker exe and the C ABI host:
// pure function from a translate-request JSON to a result JSON.

#pragma once

#include <nlohmann/json.hpp>

#include <ctranslate2/translator.h>

namespace worker_core {

inline nlohmann::json worker_translate_json(
    ctranslate2::Translator& translator,
    const nlohmann::json& req) {
  using json = nlohmann::json;
  ctranslate2::TranslationOptions options;
  options.beam_size = 1;
  options.max_decoding_length = 256;  // aligns the round-7 direct baseline + probes; 512 lets MADLAD greedy run long on a few inputs
  options.return_scores = false;
  // NOTE: greedy opus-mt short-input repetition loops ('Component' ->
  // '构成部分'x6) are folded POST-decode in translation-core
  // (pipeline::tokens::fold_repetition, applied by the broker), not by
  // decode-time penalties: repetition_penalty measurably perturbs
  // normal translations (P7B corpus BLEU 58.07 -> 55.32).

  std::vector<std::vector<std::string>> batch;
  std::vector<std::string> ids;
  for (const auto& run : req.at("runs")) {
    ids.push_back(run.at("id").get<std::string>());
    batch.push_back(run.at("tokens").get<std::vector<std::string>>());
  }
  if (batch.empty()) {
    return json{{"type", "error"}, {"requestId", req.value("requestId", "")},
                {"message", "empty batch"}};
  }

  const size_t kMaxRunTokens = 512;
  const size_t kMaxBatchTokens = 512;
  for (const auto& toks : batch) {
    if (toks.size() > kMaxRunTokens) {
      return json{{"type", "error"}, {"requestId", req.value("requestId", "")},
                  {"message", "run exceeds maxInputTokens"}};
    }
  }

  json runs_out = json::array();
  size_t i = 0;
  while (i < batch.size()) {
    std::vector<std::vector<std::string>> sub;
    std::vector<size_t> sub_idx;
    size_t tokens_in_sub = 0;
    while (i < batch.size()) {
      const size_t n = batch[i].size();
      if (!sub.empty() && tokens_in_sub + n > kMaxBatchTokens) break;
      tokens_in_sub += n;
      sub_idx.push_back(i);
      sub.push_back(std::move(batch[i]));
      ++i;
    }
    const auto results = translator.translate_batch(sub, options);
    for (size_t k = 0; k < results.size(); ++k) {
      const auto& hyp = results[k].hypotheses.at(0);
      runs_out.push_back(json{{"id", ids[sub_idx[k]]}, {"outputTokens", hyp}});
    }
  }
  return json{{"type", "result"}, {"requestId", req.value("requestId", "")},
              {"runs", std::move(runs_out)}};
}

}  // namespace worker_core
