#include "c-api.h"
#include <algorithm>
#include <fcntl.h>
#include <filesystem>
#include <io.h>
#include <iostream>
#include <string_view>
#include <thread>
#include <vector>

static std::string_view language(std::string_view label) {
    if (label.size() >= 4 && label.substr(0, 2) == "<|" && label.substr(label.size() - 2) == "|>")
        label = label.substr(2, label.size() - 4);
    if (label == "yue") return "zh";
    if (label == "zh" || label == "en" || label == "ja" || label == "ko") return label;
    return "auto";
}

int wmain(int argc, wchar_t **argv) {
    if (argc != 3) return 1;
    _setmode(_fileno(stdin), _O_BINARY);
    const auto model = std::filesystem::path(argv[1]).u8string();
    const auto source = std::filesystem::path(argv[2]).u8string();
    SherpaOnnxOfflineRecognizerConfig config{};
    config.decoding_method = "greedy_search";
    config.model_config.provider = "cpu";
    config.model_config.num_threads = std::clamp(std::thread::hardware_concurrency() / 2, 1u, 4u);
    config.model_config.tokens = "tokens.txt";
    config.model_config.sense_voice.model = model.c_str();
    config.model_config.sense_voice.language = source.c_str();
    config.model_config.sense_voice.use_itn = 1;
    const auto *recognizer = SherpaOnnxCreateOfflineRecognizer(&config);
    if (!recognizer) {
        std::cout << "-无法加载 SenseVoiceSmall 模型或词表" << std::endl;
        return 1;
    }

    std::cout << "+ready" << std::endl;
    std::vector<float> audio;
    int32_t count;
    while (std::cin.read(reinterpret_cast<char *>(&count), sizeof(count))) {
        if (count <= 0 || count > 30 * 16000) break;
        audio.resize(count);
        if (!std::cin.read(reinterpret_cast<char *>(audio.data()), count * sizeof(float))) break;
        const auto *stream = SherpaOnnxCreateOfflineStream(recognizer);
        SherpaOnnxAcceptWaveformOffline(stream, 16000, audio.data(), count);
        SherpaOnnxDecodeOfflineStream(recognizer, stream);
        const auto *result = SherpaOnnxGetOfflineStreamResult(stream);
        if (result) {
            std::string text = result->text ? result->text : "";
            std::replace(text.begin(), text.end(), '\r', ' ');
            std::replace(text.begin(), text.end(), '\n', ' ');
            std::cout << '+' << language(result->lang ? result->lang : "") << '\t' << text << std::endl;
            SherpaOnnxDestroyOfflineRecognizerResult(result);
        } else {
            std::cout << "-SenseVoiceSmall 识别失败" << std::endl;
        }
        SherpaOnnxDestroyOfflineStream(stream);
    }
    SherpaOnnxDestroyOfflineRecognizer(recognizer);
}
