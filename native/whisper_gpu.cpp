#include "whisper.h"
#include "ggml-backend.h"
#include <algorithm>
#include <atomic>
#include <fcntl.h>
#include <filesystem>
#include <io.h>
#include <iostream>
#include <string_view>
#include <thread>
#include <vector>

// The pinned whisper.cpp reports its allocated weight buffer before creating the
// execution state. use_gpu alone can fall back to CPU when no device is found.
static std::atomic_bool vulkan_weights{false};
static void observe_loading(ggml_log_level, const char *message, void *) {
    const std::string_view line(message);
    if (line.find("Vulkan") != line.npos && line.find(" total size = ") != line.npos)
        vulkan_weights = true;
}

int wmain(int argc, wchar_t **argv) {
    if (argc != 3 && argc != 4) return 1;
    _setmode(_fileno(stdin), _O_BINARY);
    const auto path = std::filesystem::path(argv[1]).u8string();
    const auto source = std::filesystem::path(argv[2]).u8string();
    const bool live = argc == 4 && std::wstring_view(argv[3]) == L"--live";
    const bool kotoba = path.find("ggml-kotoba-whisper-") != std::string::npos;

    whisper_log_set(observe_loading, nullptr);
    auto options = whisper_context_default_params();
    options.use_gpu = true;
    options.gpu_device = -1;
    int index = 0;
    for (size_t i = 0; i < ggml_backend_dev_count(); ++i) {
        const auto device = ggml_backend_dev_get(i);
        const auto type = ggml_backend_dev_type(device);
        if (type != GGML_BACKEND_DEVICE_TYPE_GPU && type != GGML_BACKEND_DEVICE_TYPE_IGPU) continue;
        if (std::string_view(ggml_backend_reg_name(ggml_backend_dev_backend_reg(device))) == "Vulkan") {
            options.gpu_device = index;
            if (type == GGML_BACKEND_DEVICE_TYPE_GPU) break;
        }
        ++index;
    }
    if (options.gpu_device < 0) {
        std::cout << "-没有可用的 Vulkan 显卡，请更新驱动或选择 CPU 识别" << std::endl;
        return 1;
    }
    auto *ctx = whisper_init_from_file_with_params(path.c_str(), options);
    if (!ctx || !vulkan_weights) {
        std::cout << "-Whisper 无法将模型载入 Vulkan 显卡，请检查模型和显存" << std::endl;
        if (ctx) whisper_free(ctx);
        return 1;
    }

    auto params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    params.greedy.best_of = 1;
    params.n_threads = std::clamp(std::thread::hardware_concurrency() / 2, 1u, 4u);
    params.no_context = true;
    params.language = source.c_str();
    params.suppress_nst = true;
    params.print_progress = params.print_realtime = params.print_timestamps = params.print_special = false;
    params.single_segment = live;
    if (live) params.temperature_inc = 0;
    std::cout << "+ready" << std::endl;
    int32_t count;
    std::vector<float> audio;
    while (std::cin.read(reinterpret_cast<char *>(&count), sizeof(count))) {
        if (count <= 0 || count > WHISPER_SAMPLE_RATE * WHISPER_CHUNK_SIZE) break;
        audio.resize(count);
        if (!std::cin.read(reinterpret_cast<char *>(audio.data()), count * sizeof(float))) break;
        // Full context on rolling speech prevents repeated short Japanese hypotheses.
        params.audio_ctx = live ? 0 : std::clamp((count + 319) / 320 + 100, kotoba ? 768 : 320, 1500);
        if (whisper_full(ctx, params, audio.data(), count) != 0) {
            std::cout << "-Whisper Vulkan 语音识别失败" << std::endl;
            break;
        }
        const char *lang = source == "auto" ? whisper_lang_str(whisper_full_lang_id(ctx)) : source.c_str();
        for (int i = 0; i < whisper_full_n_segments(ctx); ++i) {
            if (whisper_full_get_segment_no_speech_prob(ctx, i) > 0.8f) continue;
            auto start = std::max<int64_t>(0, whisper_full_get_segment_t0(ctx, i)) * 10;
            auto end = std::max<int64_t>(0, whisper_full_get_segment_t1(ctx, i)) * 10;
            std::string text = whisper_full_get_segment_text(ctx, i);
            for (char &ch : text) if (ch == '\n' || ch == '\r' || ch == '\t') ch = ' ';
            std::cout << '+' << start << '\t' << end << '\t' << (lang ? lang : "auto") << '\t' << text << '\n';
        }
        std::cout << '.' << std::endl;
    }
    whisper_free(ctx);
}
