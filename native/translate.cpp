#include "llama.h"
#include <algorithm>
#include <filesystem>
#include <iostream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

// A periodic tail of at least 12 tokens and four full cycles indicates a decode loop.
static bool repeating(const llama_token *begin, int size) {
    for (int period = 1; period <= size / 4; ++period) {
        const int length = std::max(12, 4 * period);
        if (size >= length && std::equal(begin + size - length, begin + size - period,
                                         begin + size - length + period))
            return true;
    }
    return false;
}

// HY-MT1.5 uses one user message per subtitle, without a system prompt.
static std::string translate(llama_context *ctx, llama_batch_ext *batch, llama_sampler *sampler,
                             std::vector<llama_token> &cached, const std::string &instruction,
                             const std::string &text, bool live) {
    const auto *vocab = llama_model_get_vocab(llama_get_model(ctx));
    const std::string prefix = "<｜hy_begin▁of▁sentence｜><｜hy_User｜>" + instruction + "\n\n";
    const std::string prompt = prefix + text + "<｜hy_Assistant｜>";
    llama_token tokens[512];
    const int count = llama_tokenize(vocab, prompt.data(), static_cast<int>(prompt.size()),
                                    tokens, 512, false, true);
    if (count <= 0 && live) return {};
    if (count <= 0) throw std::runtime_error("单段字幕超出翻译模型输入长度");

    // Tokenization can merge across the separator. Only keep tokens fully in the instruction.
    llama_token fixed[512];
    const int n = llama_tokenize(vocab, prefix.data(), static_cast<int>(prefix.size()),
                                 fixed, 512, false, true);
    llama_pos stable = 0;
    while (stable < n && stable < count - 1 && fixed[stable] == tokens[stable]) ++stable;
    const auto memory = llama_get_memory(ctx);
    if (cached.size() > static_cast<size_t>(stable) || !std::equal(cached.begin(), cached.end(), tokens)) {
        llama_memory_clear(memory, false);
        cached.clear();
    }
    const auto keep = static_cast<llama_pos>(cached.size());
    llama_sampler_reset(sampler);
    llama_batch_ext_clear(batch);
    for (llama_pos i = keep; i < count; ++i) {
        const auto idx = llama_batch_ext_add_token(batch, 0, tokens[i]);
        llama_batch_ext_set_pos(batch, idx, &i);
    }
    llama_batch_ext_set_output_logits(batch, count - keep - 1, true);
    llama_token generated[96];
    const int limit = live ? std::clamp(2 * (count - stable - 1) + 16, 40, 96) : 256;
    bool complete = false;
    std::string result;
    for (llama_pos pos = count; pos < count + limit; ++pos) {
        if (llama_process(ctx, LLAMA_PROCESS_TYPE_DECODE, batch) != 0)
            throw std::runtime_error("翻译模型解码失败");
        const auto token = llama_sampler_sample(sampler, ctx, -1);
        if (llama_vocab_is_eog(vocab, token)) {
            complete = true;
            break;
        }
        if (live) {
            generated[pos - count] = token;
            if (repeating(generated, pos - count + 1)) break;
        }
        char piece[1024];
        const int size = llama_token_to_piece(vocab, token, piece, sizeof(piece), 0, false);
        if (size < 0) throw std::runtime_error("译文转换失败");
        std::replace(piece, piece + size, '\n', ' ');
        std::replace(piece, piece + size, '\r', ' ');
        result.append(piece, size);
        if (live && (pos - count) % 3 == 0)
            std::cout << '~' << result << std::endl;
        llama_batch_ext_clear(batch);
        llama_batch_ext_add_token(batch, 0, token);
        llama_batch_ext_set_pos(batch, 0, &pos);
        llama_batch_ext_set_output_logits(batch, 0, true);
    }
    if (!complete && !live) throw std::runtime_error("单段译文过长");
    if (!llama_memory_seq_rm(memory, 0, stable, -1))
        throw std::runtime_error("无法释放字幕上下文");
    cached.assign(fixed, fixed + stable);
    if (!complete) return {}; // A single '+' tells the live client to skip this subtitle.
    return result;
}

int wmain(int argc, wchar_t **argv) {
    const bool live = argc == 3 && std::wstring_view(argv[2]) == L"--live";
    if (argc != 2 && !live) return 1;
    ggml_backend_load_all_from_path(".");
    llama_backend_init();
    auto params = llama_model_default_params();
    params.n_gpu_layers = 0;
    auto *model = llama_model_load_from_file(std::filesystem::path(argv[1]).u8string().c_str(), params);
    if (!model) {
        std::cout << "-无法加载 HY-MT 模型，请检查模型文件" << std::endl;
        return 1;
    }
    auto settings = llama_context_default_params();
    settings.n_ctx = 1024;
    settings.n_batch = 512;
    settings.n_threads = settings.n_threads_batch = std::clamp(std::thread::hardware_concurrency() / 2, 1u, 8u);
    auto *ctx = llama_init_from_model(model, settings);
    if (!ctx) {
        std::cout << "-无法初始化翻译模型，请检查可用内存" << std::endl;
        return 1;
    }
    auto *batch = llama_batch_ext_init(ctx);
    auto *sampler = llama_sampler_chain_init(llama_sampler_chain_default_params());
    llama_sampler_chain_add(sampler, llama_sampler_init_top_k(20));
    llama_sampler_chain_add(sampler, llama_sampler_init_penalties(
        llama_vocab_n_tokens(llama_model_get_vocab(model)), 64, 1.05f, 0, 0));
    llama_sampler_chain_add(sampler, llama_sampler_init_top_p(0.6f, 1));
    llama_sampler_chain_add(sampler, llama_sampler_init_temp(0.7f));
    llama_sampler_chain_add(sampler, llama_sampler_init_dist(42));

    std::cout << "+ready" << std::endl;
    std::vector<llama_token> cached;
    std::string instruction, text;
    while (std::getline(std::cin, instruction) && std::getline(std::cin, text)) {
        try {
            const auto result = translate(ctx, batch, sampler, cached, instruction, text, live);
            std::cout << '+' << result << std::endl;
        } catch (const std::exception &error) {
            llama_memory_clear(llama_get_memory(ctx), false);
            cached.clear();
            std::cout << '-' << error.what() << std::endl;
        }
    }
    llama_sampler_free(sampler);
    llama_batch_ext_free(batch);
    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
}
