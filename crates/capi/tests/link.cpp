// A C++ program that links the library and rules on the files it is given, as a judge written in C++ would.
// Arguments: an honest report, a cheat's report, the cheat's record with no entries, what the first player
// shows, what the second shows, the cheat's one false entry as a claim, and the two greetings of a match on one
// of the game's maps.
#include "psi_rts.h"

#include <cstddef>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <vector>

static_assert(sizeof(psi_rts_verdict) == 16, "the verdict is laid out as the library writes it");
static_assert(offsetof(psi_rts_verdict, kind) == 8 && offsetof(psi_rts_verdict, lost) == 11, "and its fields");

static std::vector<uint8_t> read(const char *path) {
    std::ifstream file(path, std::ios::binary);
    return std::vector<uint8_t>(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
}

#define CHECK(what)                                              \
    if (!(what)) {                                               \
        std::fprintf(stderr, "line %d: %s\n", __LINE__, #what);  \
        return 1;                                                \
    }

int main(int argc, char **argv) {
    CHECK(argc == 9);
    const auto honest = read(argv[1]), cheat = read(argv[2]), record = read(argv[3]);
    const auto first = read(argv[4]), second = read(argv[5]), claim = read(argv[6]);
    CHECK(!honest.empty() && !cheat.empty() && !record.empty() && claim.size() == PSI_RTS_CLAIM_BYTES);

    psi_rts_verdict verdict{};
    CHECK(psi_rts_audit(honest.data(), honest.size(), &verdict) == PSI_RTS_OK);
    CHECK(verdict.kind == PSI_RTS_HONEST && verdict.turn == 8 && !verdict.lost[0] && !verdict.lost[1]);

    CHECK(psi_rts_audit(cheat.data(), cheat.size(), &verdict) == PSI_RTS_OK);
    CHECK(verdict.kind == PSI_RTS_FRAUD && verdict.player == 1 && verdict.turn == 3);
    CHECK(verdict.message == PSI_RTS_TURN);

    // The same from one entry, with none of the record's.
    verdict = {};
    CHECK(psi_rts_claim_signed(record.data(), record.size(), claim.data(), claim.size()) == 1);
    CHECK(psi_rts_dispute(record.data(), record.size(), first.data(), first.size(), second.data(), second.size(),
                          claim.data(), claim.size(), &verdict) == PSI_RTS_OK);
    CHECK(verdict.kind == PSI_RTS_FRAUD && verdict.player == 1 && verdict.turn == 3);
    CHECK(verdict.message == PSI_RTS_TURN);

    // What a player shows is its own, for its own seat.
    CHECK(psi_rts_shown_signed(record.data(), record.size(), first.data(), first.size(), 0) == 1);
    CHECK(psi_rts_shown_signed(record.data(), record.size(), first.data(), first.size(), 1) == 0);
    CHECK(psi_rts_shown_signed(record.data(), record.size(), claim.data(), claim.size(), 0) == PSI_RTS_UNREADABLE);

    // With no claim the ruling is how the honest game stands.
    CHECK(psi_rts_dispute(record.data(), record.size(), first.data(), first.size(), second.data(), second.size(),
                          nullptr, 0, &verdict) == PSI_RTS_OK);
    CHECK(verdict.kind == PSI_RTS_HONEST && verdict.turn == 8);

    uint8_t id[32] = {0};
    CHECK(psi_rts_match_id(record.data(), record.size(), id) == PSI_RTS_OK);
    CHECK(psi_rts_audit(claim.data(), claim.size(), &verdict) == PSI_RTS_UNREADABLE);
    CHECK(psi_rts_dispute(record.data(), record.size(), first.data(), first.size(), first.data(), first.size(),
                          nullptr, 0, &verdict) == PSI_RTS_NOT_SHOWN);

    // Two greetings make a record with no entries, which names its match.
    const auto hello_first = read(argv[7]), hello_second = read(argv[8]);
    size_t length = 0;
    CHECK(psi_rts_case(hello_first.data(), hello_first.size(), hello_second.data(), hello_second.size(), nullptr, 0,
                       &length) == PSI_RTS_TOO_SMALL);
    std::vector<uint8_t> made(length);
    CHECK(psi_rts_case(hello_first.data(), hello_first.size(), hello_second.data(), hello_second.size(),
                       made.data(), made.size(), &length) == PSI_RTS_OK);
    CHECK(psi_rts_match_id(made.data(), made.size(), id) == PSI_RTS_OK);
    CHECK(psi_rts_case(hello_second.data(), hello_second.size(), hello_first.data(), hello_first.size(),
                       made.data(), made.size(), &length) == PSI_RTS_NO_MATCH);
    std::puts("ok");
    return 0;
}
