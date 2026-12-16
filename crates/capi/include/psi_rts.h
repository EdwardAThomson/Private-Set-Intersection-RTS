/* psi-rts: the audit and the dispute check, for a judge written in C or C++.
 *
 * Link libpsi_rts.a (cargo build --release -p capi; on Linux add -lpthread -ldl -lm).
 *
 * Every function takes bytes and gives a number: PSI_RTS_OK when it has ruled, and then *verdict holds the
 * ruling; a negative number when what it was handed cannot be used, and then *verdict is not written. Nothing
 * is kept between calls, nothing is allocated for the caller, and the same bytes give the same answer on every
 * machine. The bytes are the files the game writes: a record (split::audit::Transcript), what a player shows
 * (split::audit::Shown), a report (split::audit::Report) and a claim (split::audit::Claim).
 */
#ifndef PSI_RTS_H
#define PSI_RTS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define PSI_RTS_OK 0
#define PSI_RTS_UNREADABLE (-1) /* some of the bytes are not what they should be, or a pointer is null */
#define PSI_RTS_NOT_SHOWN (-2)  /* a ruling needs what both players show, and one is missing */
#define PSI_RTS_NOT_SIGNED (-3) /* what a player shows is not signed by that player for this match */
#define PSI_RTS_FAILED (-4)     /* the library itself failed; a fault to report */
#define PSI_RTS_NO_MATCH (-5)   /* the two greetings do not make a match: see psi_rts_case */
#define PSI_RTS_TOO_SMALL (-6)  /* the room given for an answer is too small; the length needed is written */

#define PSI_RTS_CLAIM_BYTES 102

enum psi_rts_kind {
    PSI_RTS_HONEST = 0,        /* turns, lost: every message judged is the one an honest machine sends */
    PSI_RTS_FRAUD = 1,         /* player, turn, message: the first message an honest machine would not send */
    PSI_RTS_WRONG_KEY = 2,     /* player: showed a master key that is not the one promised */
    PSI_RTS_BAD_SIGNATURE = 3, /* entry: that entry of the record is not signed by its sender */
    PSI_RTS_BAD_RECORD = 4,    /* the greetings cannot be read, or are not for this map and these settings */
    PSI_RTS_NO_ROOM = 5        /* player, turn: an honest machine ran out of room; the settings were too small */
};

enum psi_rts_message { PSI_RTS_ASK = 0, PSI_RTS_ANSWER = 1, PSI_RTS_TURN = 2 };

typedef struct psi_rts_verdict {
    uint32_t turn;   /* FRAUD, NO_ROOM: the turn. HONEST: how many turns were played */
    uint32_t entry;  /* BAD_SIGNATURE: which entry of the record */
    uint8_t kind;    /* an enum psi_rts_kind */
    uint8_t player;  /* FRAUD, WRONG_KEY, NO_ROOM: 0 or 1 */
    uint8_t message; /* FRAUD: an enum psi_rts_message */
    uint8_t lost[2]; /* HONEST: 1 for each player that has lost */
} psi_rts_verdict;

/* Audits a whole match from a report: the record and what both players show. */
int psi_rts_audit(const uint8_t *report, size_t report_length, psi_rts_verdict *verdict);

/* Rules from what both players show and single entries of the record, without the record's entries.
 * `record` is a record whose entries may be none: its map, settings and greetings are what is read.
 * `claims` is `claims_length` bytes, a whole number of claims of PSI_RTS_CLAIM_BYTES each, and may be none.
 * The earliest false claim decides; a claim not signed for its place is passed over. */
int psi_rts_dispute(const uint8_t *record, size_t record_length,
                    const uint8_t *shown_first, size_t shown_first_length,
                    const uint8_t *shown_second, size_t shown_second_length,
                    const uint8_t *claims, size_t claims_length,
                    psi_rts_verdict *verdict);

/* 1 if the claim is signed by its player for this match and its place in it, 0 if it is not. */
int psi_rts_claim_signed(const uint8_t *record, size_t record_length, const uint8_t *claim, size_t claim_length);

/* 1 if `shown` is what the player in seat `player` (0 or 1) shows, signed by that player for this match; 0 if
 * it is for the other seat or is not signed so. A judge that takes what players show one at a time asks this
 * of each as it comes, so that psi_rts_dispute is never handed one that is not signed. */
int psi_rts_shown_signed(const uint8_t *record, size_t record_length, const uint8_t *shown, size_t shown_length,
                         uint8_t player);

/* Makes the record of a match that has no entries yet, from the two players' greetings: what a judge that was
 * handed the greetings and nothing else gives psi_rts_dispute, psi_rts_claim_signed and psi_rts_match_id.
 * PSI_RTS_NO_MATCH if the greetings are not for seats 0 and 1 in that order, do not agree on the settings, or
 * are for no map of the game's (a greeting holds its map's hash). The record is written at `record`, which
 * has room for `room` bytes, and its length at `length`; if the room is too small nothing is written but the
 * length needed, and the answer is PSI_RTS_TOO_SMALL. */
int psi_rts_case(const uint8_t *hello_first, size_t hello_first_length,
                 const uint8_t *hello_second, size_t hello_second_length,
                 uint8_t *record, size_t room, size_t *length);

/* Writes the 32 bytes that name the record's match at `id`. */
int psi_rts_match_id(const uint8_t *record, size_t record_length, uint8_t *id);

#ifdef __cplusplus
}
#endif

#endif
