// Writes test vectors from the C++ PSI library (EdwardAThomson/Private-Set-Intersection) so the Rust port in
// crates/psi can be checked byte for byte. See tools/vectors/README.md for how to build and run it.
//
// Output is plain text: a "[name]" line starts a case, then "key = value" lines. A key that repeats is a list.
// Bytes are lower-case hex; elements are written as they are.

#include <array>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

#include "blake3_utils.h"
#include "crypto_utils.h"
#include "derivation.h"
#include "psi_protocol.h"
#include "random_utils.h"

extern "C" {
#include <sodium.h>
}

namespace {

std::string hex(const unsigned char* data, std::size_t size) {
    static const char* digits = "0123456789abcdef";
    std::string out;
    for (std::size_t i = 0; i < size; ++i) {
        out.push_back(digits[data[i] >> 4]);
        out.push_back(digits[data[i] & 0x0F]);
    }
    return out;
}

template <typename T>
std::string hex(const T& bytes) {
    return hex(bytes.data(), bytes.size());
}

void line(const char* key, const std::string& value) {
    std::printf("%s = %s\n", key, value.c_str());
}

std::array<unsigned char, 32> filled(unsigned char first, unsigned char step) {
    std::array<unsigned char, 32> out{};
    for (std::size_t i = 0; i < out.size(); ++i) {
        out[i] = static_cast<unsigned char>(first + step * i);
    }
    return out;
}

void primitives() {
    std::printf("[primitives]\n");
    const std::vector<std::string> messages = {"", "0 0", "450 450", "L400:3 5", "L8:-2 17", "D:0011223344556677"};
    for (const auto& message : messages) {
        line("message", message);
        const auto point = hashToGroup(message);
        line("point", hex(point));
        const auto key = hashPointToKey(point);
        line("key", hex(key));
        line("tag", hex(keyToMembershipTag(key)));
    }

    const auto seed = filled(1, 3);
    line("chain_seed", hex(seed));
    for (const auto& value : deriveRandomValues(4, seed)) {
        line("chain", hex(value));
        line("chain_scalar", hex(scalarFromDerived(value)));
    }

    // A value above the group order, and zero, to pin the reduction.
    std::array<unsigned char, 32> high{};
    high.fill(0xFF);
    line("reduce_in", hex(high));
    line("reduce_out", hex(scalarFromDerived(high)));
    std::array<unsigned char, 32> zero{};
    line("reduce_in", hex(zero));
    line("reduce_out", hex(scalarFromDerived(zero)));

    const auto master = filled(7, 5);
    line("master", hex(master));
    const std::uint64_t turns[] = {0, 1, 4294967297ULL};
    for (const auto turn : turns) {
        line("turn", std::to_string(turn));
        const auto ts = turnSeed(master, turn);
        line("turn_seed", hex(ts));
        line("subseed_0_0_0", hex(subseed(ts, 0, 0, 0)));
        line("subseed_1_1_2", hex(subseed(ts, 1, 1, 2)));
        line("subseed_258_0_3", hex(subseed(ts, 258, 0, 3)));
    }
}

// The cipher of the sealed packets, as libsodium has it, with the fixed nonce the Rust crate uses. The C++ library's
// own secretbox mode draws a random nonce, so this pins the cipher and not that mode.
void secretbox() {
    std::printf("[secretbox]\n");
    const auto key = filled(42, 9);
    const unsigned char nonce[crypto_secretbox_NONCEBYTES] = {0};
    const std::vector<std::string> messages = {"", "tank 31 7 hp 80", std::string(48, 'x')};
    line("key", hex(key));
    for (const auto& message : messages) {
        std::vector<unsigned char> sealed(message.size() + crypto_secretbox_MACBYTES);
        crypto_secretbox_easy(sealed.data(), reinterpret_cast<const unsigned char*>(message.data()), message.size(),
                              nonce, key.data());
        line("message", message);
        line("sealed", hex(sealed));
    }
}

// One direction of one turn, as src/session.cpp runs it: the receiver ("Alice") asks, the sender ("Bob") holds.
void exchange(const char* name,
              const std::array<unsigned char, 32>& senderMaster,
              const std::array<unsigned char, 32>& receiverMaster,
              std::uint64_t turn,
              std::uint32_t level,
              std::uint8_t dir,
              std::size_t senderMax,
              std::size_t receiverMax,
              const std::vector<std::string>& senderElements,
              const std::vector<std::string>& receiverElements) {
    std::printf("[%s]\n", name);
    line("sender_master", hex(senderMaster));
    line("receiver_master", hex(receiverMaster));
    line("turn", std::to_string(turn));
    line("level", std::to_string(level));
    line("dir", std::to_string(dir));
    line("sender_max", std::to_string(senderMax));
    line("receiver_max", std::to_string(receiverMax));
    for (const auto& e : senderElements) line("sender_element", e);
    for (const auto& e : receiverElements) line("receiver_element", e);

    const auto senderSeed = turnSeed(senderMaster, turn);
    const auto receiverSeed = turnSeed(receiverMaster, turn);
    line("sender_commitment", hex(computeCommitment(senderElements, senderSeed)));
    line("receiver_commitment", hex(computeCommitment(receiverElements, receiverSeed)));

    const auto senderPadded = padElements(senderElements, senderMax, subseed(senderSeed, level, dir, 2));
    const auto receiverPadded = padElements(receiverElements, receiverMax, subseed(receiverSeed, level, dir, 2));
    for (const auto& e : senderPadded) line("sender_padded", e);
    for (const auto& e : receiverPadded) line("receiver_padded", e);

    DeterministicRng senderRng(senderSeed, level, dir);
    DeterministicRng receiverRng(receiverSeed, level, dir);

    auto first = bobCreateInitialTagMessageFromElements(senderPadded, nullptr, &senderRng);
    line("sender_scalar", hex(first.state.privateScalar));
    for (const auto& tag : first.tags) line("tag", hex(tag));

    auto second = aliceProcessBobTagMessageFromElements(first.serialized, receiverPadded, nullptr, &receiverRng);
    for (const auto& scalar : second.state.randomScalars) line("blinding", hex(scalar));
    for (const auto& value : second.values) line("blinded", hex(value.blindedPointEncoded));

    auto third = bobProcessAliceMessage(second.serialized, first.state);
    for (const auto& value : third.values) line("transformed", hex(value.transformedPointEncoded));

    for (const auto& match : aliceFinalizeIntersectionTags(third.serialized, second.state)) {
        line("match", match.element);
        line("match_key", hex(match.symmetricKey));
    }
}

}  // namespace

int main() {
    if (sodium_init() < 0) {
        return 1;
    }
    std::printf("# Written by tools/vectors/gen_vectors.cpp from the C++ PSI library. Do not edit by hand.\n");
    primitives();
    secretbox();

    exchange("small", filled(11, 1), filled(200, 7), 7, 0, 0, 8, 8,
             {"3 4", "10 10", "12 9", "0 0"},
             {"10 10", "5 5", "0 0", "99 1", "12 8"});

    // Cascade-style elements, different sizes on each side, the other direction, a later turn. The receiver's
    // set holds one element twice, to pin how a repeat is matched.
    std::vector<std::string> owner;
    std::vector<std::string> seer;
    for (int i = 0; i < 20; ++i) {
        owner.push_back("L1:" + std::to_string(3 * i) + " " + std::to_string(40 - i));
    }
    for (int x = 0; x < 9; ++x) {
        for (int y = 30; y < 36; ++y) {
            seer.push_back("L1:" + std::to_string(x * 3) + " " + std::to_string(y));
        }
    }
    seer.push_back("L1:15 35");
    exchange("cells", filled(90, 13), filled(33, 2), 1234, 1, 1, 32, 64, owner, seer);

    // Nothing in common, and an empty sender set that is all padding.
    exchange("apart", filled(1, 1), filled(2, 2), 0, 0, 0, 4, 4, {}, {"1 1", "2 2"});
    return 0;
}
