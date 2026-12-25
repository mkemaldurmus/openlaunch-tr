/*
 * Host self-test for tools/mock_j2534.c (builds on Linux and Windows CI).
 * Calls the exported functions with the classic SAE J2534-1 04.04 ABI and
 * the same struct layouts that crates/openlaunch-core/src/j2534.rs declares
 * for WinJ2534 (minus the Win32 LoadLibrary layer).
 *
 * Build/run:
 *   gcc -std=c11 -Wall -Wextra -Werror -pedantic tools/mock_j2534.c \
 *       tools/j2534_mock_selftest.c -o /tmp/j2534_mock_selftest
 *   /tmp/j2534_mock_selftest
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define PROTOCOL_CAN 5u
#define PROTOCOL_ISO15765 6u
#define CAN_29BIT_ID 0x00000100u
#define CAN_ID_BOTH 0x00000800u
#define FILTER_PASS 1u
#define FILTER_BLOCK 2u
#define FILTER_FLOW_CONTROL 3u
#define STATUS_NOERROR 0u
#define ERR_TIMEOUT 0x09u
#define ERR_BUFFER_EMPTY 0x10u
#define ERR_NO_FLOW_CONTROL 0x17u
#define ERR_INVALID_BAUDRATE 0x19u
#define ERR_INVALID_CHANNEL 0x02u
#define ERR_INVALID_PROTOCOL 0x03u
#define ERR_INVALID_DEVICE 0x1Au

typedef struct {
    uint32_t protocol_id;
    uint32_t rx_status;
    uint32_t tx_flags;
    uint32_t timestamp;
    uint32_t data_size;
    uint32_t extra_data_index;
    uint8_t data[4128];
} PassthruMsg;

_Static_assert(sizeof(PassthruMsg) == 4152, "PassthruMsg size");

extern int32_t PassThruOpen(const char *name, uint32_t *device_id);
extern int32_t PassThruClose(uint32_t device_id);
extern int32_t PassThruConnect(uint32_t device_id, uint32_t protocol_id,
                               uint32_t flags, uint32_t baud,
                               uint32_t *channel_id);
extern int32_t PassThruDisconnect(uint32_t channel_id);
extern int32_t PassThruReadMsgs(uint32_t channel_id, PassthruMsg *msgs,
                                uint32_t *num_msgs, uint32_t timeout_ms);
extern int32_t PassThruWriteMsgs(uint32_t channel_id, const PassthruMsg *msgs,
                                 uint32_t *num_msgs, uint32_t timeout_ms);
extern int32_t PassThruStartMsgFilter(uint32_t channel_id, uint32_t filter_type,
                                      const PassthruMsg *mask,
                                      const PassthruMsg *pattern,
                                      const PassthruMsg *flow,
                                      uint32_t *filter_id);
extern int32_t PassThruStopMsgFilter(uint32_t channel_id, uint32_t filter_id);
extern int32_t PassThruGetLastError(char *description);
extern int32_t PassThruIoctl(uint32_t channel_id, uint32_t ioctl_id,
                             const void *input, void *output);
extern int32_t PassThruReadVersion(uint32_t device_id, char *firmware,
                                   char *dll, char *api);

static int g_checks = 0;

#define CHECK(cond, ...)                                                       \
    do {                                                                       \
        g_checks++;                                                            \
        if (!(cond)) {                                                         \
            fprintf(stderr, "FAIL %s:%d: ", __FILE__, __LINE__);               \
            fprintf(stderr, __VA_ARGS__);                                      \
            fprintf(stderr, "\n");                                             \
            exit(1);                                                           \
        }                                                                      \
    } while (0)

static void last_error(char *buf, size_t cap) {
    char err[256];
    int32_t status = PassThruGetLastError(err);
    CHECK(status == 0, "GetLastError status %d", (int)status);
    snprintf(buf, cap, "%s", err);
}

static PassthruMsg make_msg(uint32_t protocol_id, uint32_t tx_flags,
                            uint32_t can_id, const uint8_t *payload,
                            uint32_t payload_len) {
    PassthruMsg msg;
    uint32_t i;
    memset(&msg, 0, sizeof(msg));
    msg.protocol_id = protocol_id;
    msg.tx_flags = tx_flags;
    msg.data_size = 4u + payload_len;
    msg.extra_data_index = msg.data_size;
    msg.data[0] = (uint8_t)((can_id >> 24) & 0xFFu);
    msg.data[1] = (uint8_t)((can_id >> 16) & 0xFFu);
    msg.data[2] = (uint8_t)((can_id >> 8) & 0xFFu);
    msg.data[3] = (uint8_t)(can_id & 0xFFu);
    for (i = 0; i < payload_len; i++) {
        msg.data[4u + i] = payload[i];
    }
    return msg;
}

static int32_t write_frame(uint32_t channel, uint32_t protocol_id,
                           uint32_t can_id, const uint8_t *payload,
                           uint32_t payload_len) {
    PassthruMsg msg = make_msg(protocol_id, 0u, can_id, payload, payload_len);
    uint32_t count = 1u;
    int32_t status = PassThruWriteMsgs(channel, &msg, &count, 100u);
    CHECK(count == 1u, "write count %u", count);
    return status;
}

static int32_t read_msgs(uint32_t channel, PassthruMsg *msgs, uint32_t *count,
                         uint32_t max, uint32_t timeout_ms) {
    *count = max;
    return PassThruReadMsgs(channel, msgs, count, timeout_ms);
}

static void hex_dump(const char *label, const uint8_t *data, uint32_t len) {
    uint32_t i;
    printf("  %s:", label);
    for (i = 0; i < len; i++) {
        printf(" %02X", data[i]);
    }
    printf("\n");
}

/* Reassemble an ISO-TP SF/FF+CF response from raw CAN frames. */
static int reassemble_responses(const PassthruMsg *msgs, uint32_t count,
                                uint8_t *out, uint32_t out_cap,
                                uint32_t *out_len) {
    uint32_t have = 0u;
    uint32_t total = 0u;
    int in_multi = 0;
    uint8_t next_seq = 1u;
    uint32_t i;
    for (i = 0; i < count; i++) {
        const uint8_t *d = msgs[i].data + 4;
        uint32_t len = msgs[i].data_size - 4u;
        uint8_t pci;
        CHECK(len >= 1u, "empty CAN frame");
        pci = (uint8_t)(d[0] >> 4);
        if (pci == 0u) {
            uint32_t sf_len = (uint32_t)(d[0] & 0x0Fu);
            CHECK(sf_len + 1u <= len, "bad SF");
            memcpy(out, d + 1, sf_len);
            have = sf_len;
            total = sf_len;
            in_multi = 0;
        } else if (pci == 1u) {
            uint32_t chunk;
            total = (((uint32_t)(d[0] & 0x0Fu)) << 8) | d[1];
            chunk = len - 2u;
            CHECK(total <= out_cap, "total too big");
            memcpy(out, d + 2, chunk);
            have = chunk;
            next_seq = 1u;
            in_multi = 1;
        } else if (pci == 2u) {
            uint32_t chunk;
            CHECK(in_multi, "CF without FF");
            CHECK((d[0] & 0x0Fu) == next_seq, "bad CF seq");
            chunk = len - 1u;
            if (chunk > total - have) {
                chunk = total - have;
            }
            memcpy(out + have, d + 1, chunk);
            have += chunk;
            next_seq = (uint8_t)((next_seq + 1u) & 0x0Fu);
        } else {
            CHECK(0, "unexpected PCI %u", pci);
        }
    }
    *out_len = have;
    return total > 0u && have == total;
}

static void send_uds_and_read_sf(uint32_t channel, uint32_t protocol_id,
                                 uint32_t can_id, const uint8_t *req,
                                 uint32_t req_len, PassthruMsg *out,
                                 uint32_t *out_count) {
    int32_t status = write_frame(channel, protocol_id, can_id, req, req_len);
    CHECK(status == 0, "write_frame failed 0x%X", (unsigned)status);
    status = read_msgs(channel, out, out_count, 8u, 100u);
    CHECK(status == 0, "read_msgs failed 0x%X", (unsigned)status);
    CHECK(*out_count == 1u, "expected 1 response msg, got %u", *out_count);
}

static void print_obd_status(const uint8_t *payload, uint32_t len) {
    static const char *spark_monitors[8] = {
        "Catalyst", "Heated catalyst", "Evaporative system",
        "Secondary air system", "Gasoline particulate filter",
        "Oxygen sensor", "Oxygen sensor heater", "EGR/VVT system"};
    uint8_t a, b, c, d;
    int compression;
    int complete = 1;
    uint32_t i;
    CHECK(len == 6u && payload[0] == 0x41u && payload[1] == 0x01u,
          "bad PID 01 payload");
    a = payload[2];
    b = payload[3];
    c = payload[4];
    d = payload[5];
    compression = (b & 0x08u) != 0u;
    printf(
        "  obd-status decoded: mil=%s dtc_count=%u ignition=%s "
        "readiness_complete=",
        (a & 0x80u) ? "true" : "false", (unsigned)(a & 0x7Fu),
        compression ? "diesel" : "spark");
    for (i = 0; i < 3u; i++) {
        if ((b & (1u << i)) && (b & (1u << (i + 4u)))) {
            complete = 0;
        }
    }
    if (!compression) {
        for (i = 0; i < 8u; i++) {
            if ((c & (1u << i)) && (d & (1u << i))) {
                complete = 0;
            }
        }
    }
    printf("%s monitors=[", complete ? "true" : "false");
    for (i = 0; i < 3u; i++) {
        static const char *core[3] = {"Misfire", "Fuel system", "Components"};
        printf("%s%s:%s", i ? "," : "", core[i],
               (b & (1u << i)) ? (((b & (1u << (i + 4u))) ? "incomplete" : "complete")) : "unsupported");
    }
    for (i = 0; i < 8u; i++) {
        printf(",%s:%s", spark_monitors[i],
               (c & (1u << i)) ? ((d & (1u << i)) ? "incomplete" : "complete") : "unsupported");
    }
    printf("]\n");
}

int main(void) {
    uint32_t dev = 0u, ch = 0u, ch2 = 0u;
    uint32_t count = 0u;
    int32_t status;
    char err[256];
    PassthruMsg msgs[8];
    PassthruMsg filter_msg;

    printf("mock_j2534 Linux host harness\n");

    /* --- open + ABI/error paths --------------------------------------- */
    status = PassThruOpen("", &dev);
    CHECK(status == 0 && dev == 1u, "open failed status=%d dev=%u",
          (int)status, dev);
    printf("PassThruOpen -> device %u\n", dev);

    status = PassThruConnect(dev, PROTOCOL_CAN, CAN_ID_BOTH, 123456u, &ch);
    CHECK(status == ERR_INVALID_BAUDRATE, "bad baud status 0x%X",
          (unsigned)status);
    last_error(err, sizeof(err));
    CHECK(strstr(err, "123456") != NULL && strstr(err, "baud") != NULL,
          "unexpected baud error: %s", err);
    printf("invalid baud -> 0x%02X, GetLastError: %s\n", (unsigned)status, err);

    status = PassThruConnect(dev, 99u, 0u, 500000u, &ch);
    CHECK(status == ERR_INVALID_PROTOCOL, "bad protocol status 0x%X",
          (unsigned)status);
    last_error(err, sizeof(err));
    CHECK(strstr(err, "protocol") != NULL, "unexpected protocol error: %s", err);
    printf("invalid protocol -> 0x%02X, GetLastError: %s\n", (unsigned)status, err);

    count = 8u;
    status = PassThruReadMsgs(999u, msgs, &count, 100u);
    CHECK(status == ERR_INVALID_CHANNEL && count == 0u,
          "unknown channel status 0x%X count %u", (unsigned)status, count);
    last_error(err, sizeof(err));
    CHECK(strstr(err, "999") != NULL, "unexpected channel error: %s", err);
    printf("unknown channel -> 0x%02X, GetLastError: %s\n", (unsigned)status, err);

    status = PassThruWriteMsgs(999u, msgs, &count, 100u);
    CHECK(status == ERR_INVALID_CHANNEL, "write unknown channel 0x%X",
          (unsigned)status);

    status = PassThruConnect(dev, PROTOCOL_CAN, CAN_ID_BOTH, 500000u, &ch);
    CHECK(status == 0 && ch == 1u, "connect failed status=0x%X ch=%u",
          (unsigned)status, ch);
    printf("PassThruConnect(CAN, 500000) -> channel %u\n", ch);

    status = read_msgs(ch, msgs, &count, 8u, 100u);
    CHECK(status == ERR_TIMEOUT && count == 0u,
          "empty read status 0x%X count %u", (unsigned)status, count);
    last_error(err, sizeof(err));
    printf("empty PassThruReadMsgs -> 0x%02X, GetLastError: %s\n",
           (unsigned)status, err);

    /* --- read-vin renault 0 over PROTOCOL_CAN ------------------------- */
    {
        static const uint8_t req[] = {0x03u, 0x22u, 0xF1u, 0x90u};
        static const uint8_t fc[] = {0x30u, 0x00u, 0x00u};
        uint8_t assembled[64];
        uint32_t assembled_len = 0u;
        uint8_t vin[18];
        PassthruMsg ff_msg;

        status = write_frame(ch, PROTOCOL_CAN, 0x7E0u, req, sizeof(req));
        CHECK(status == 0, "VIN request write failed 0x%X", (unsigned)status);
        status = read_msgs(ch, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 1u, "expected FF, status=0x%X count=%u",
              (unsigned)status, count);
        CHECK(msgs[0].protocol_id == PROTOCOL_CAN, "msg protocol %u",
              msgs[0].protocol_id);
        CHECK(msgs[0].data_size == 12u, "FF data_size %u", msgs[0].data_size);
        CHECK(msgs[0].data[0] == 0 && msgs[0].data[1] == 0 &&
                  msgs[0].data[2] == 0x07 && msgs[0].data[3] == 0xE8,
              "FF CAN id mismatch");
        CHECK(msgs[0].data[4] == 0x10u && msgs[0].data[5] == 0x14u,
              "FF PCI mismatch");
        hex_dump("RX VIN FF", msgs[0].data + 4, msgs[0].data_size - 4u);
        ff_msg = msgs[0];

        status = write_frame(ch, PROTOCOL_CAN, 0x7E0u, fc, sizeof(fc));
        CHECK(status == 0, "FC write failed 0x%X", (unsigned)status);
        status = read_msgs(ch, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 2u,
              "expected 2 CFs, status=0x%X count=%u", (unsigned)status, count);
        hex_dump("RX VIN CF1", msgs[0].data + 4, msgs[0].data_size - 4u);
        hex_dump("RX VIN CF2", msgs[1].data + 4, msgs[1].data_size - 4u);
        CHECK(msgs[0].data[4] == 0x21u && msgs[1].data[4] == 0x22u,
              "CF sequence mismatch");
        {
            PassthruMsg all[3];
            all[0] = ff_msg;
            all[1] = msgs[0];
            all[2] = msgs[1];
            CHECK(reassemble_responses(all, 3u, assembled, sizeof(assembled),
                                       &assembled_len),
                  "reassembly incomplete");
        }
        CHECK(assembled_len == 20u, "VIN payload len %u", assembled_len);
        CHECK(assembled[0] == 0x62u && assembled[1] == 0xF1u &&
                  assembled[2] == 0x90u,
              "VIN DID echo mismatch");
        memcpy(vin, assembled + 3, 17u);
        vin[17] = '\0';
        CHECK(strcmp((const char *)vin, "VF112345678901234") == 0,
              "VIN mismatch: %s", vin);
        hex_dump("VIN payload", assembled, assembled_len);
        printf("  VIN = %s\n", vin);
    }

    /* --- obd-status renault (functional 0x7DF, PID 01) ---------------- */
    {
        static const uint8_t req01[] = {0x02u, 0x01u, 0x01u};
        static const uint8_t exp01[] = {0x06u, 0x41u, 0x01u,
                                        0x00u, 0x07u, 0xE5u, 0x00u};
        status = write_frame(ch, PROTOCOL_CAN, 0x7DFu, req01, sizeof(req01));
        CHECK(status == 0, "OBD 01 01 write failed 0x%X", (unsigned)status);
        status = read_msgs(ch, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 1u, "OBD 01 01 read status=0x%X count=%u",
              (unsigned)status, count);
        CHECK(msgs[0].data_size == 4u + sizeof(exp01), "OBD 01 len %u",
              msgs[0].data_size);
        CHECK(memcmp(msgs[0].data + 4, exp01, sizeof(exp01)) == 0,
              "OBD 01 payload mismatch");
        hex_dump("RX OBD 01 01", msgs[0].data + 4, msgs[0].data_size - 4u);
        print_obd_status(msgs[0].data + 5, msgs[0].data_size - 5u);
    }

    /* --- OBD PID 00/20/40/0C/05/42 + unknown PID ---------------------- */
    {
        struct {
            uint8_t pid;
            uint8_t expected[8];
            uint32_t expected_len;
            const char *label;
        } cases[] = {
            {0x00u, {0x06u, 0x41u, 0x00u, 0x88u, 0x19u, 0x00u, 0x01u}, 7u,
             "PID 00 supported bitmap"},
            {0x20u, {0x06u, 0x41u, 0x20u, 0x00u, 0x00u, 0x00u, 0x01u}, 7u,
             "PID 20 supported bitmap (0x40)"},
            {0x40u, {0x06u, 0x41u, 0x40u, 0x00u, 0x00u, 0x00u, 0x00u}, 7u,
             "PID 40 supported bitmap (none)"},
            {0x0Cu, {0x04u, 0x41u, 0x0Cu, 0x0Cu, 0x30u}, 5u, "PID 0C RPM 780"},
            {0x05u, {0x03u, 0x41u, 0x05u, 0x82u}, 4u, "PID 05 coolant 90 C"},
            {0x42u, {0x04u, 0x41u, 0x42u, 0x37u, 0x78u}, 5u,
             "PID 42 voltage 14.2 V"},
            {0x99u, {0x03u, 0x7Fu, 0x01u, 0x12u}, 4u,
             "unknown PID negative response"},
        };
        size_t i;
        for (i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
            uint8_t req[3];
            PassthruMsg out[2];
            uint32_t out_count = 0u;
            req[0] = 0x02u; /* ISO-TP single-frame PCI: length 2 */
            req[1] = 0x01u;
            req[2] = cases[i].pid;
            send_uds_and_read_sf(ch, PROTOCOL_CAN, 0x7DFu, req, 3u, out,
                                 &out_count);
            CHECK(out[0].data_size == 4u + cases[i].expected_len,
                  "%s: len %u", cases[i].label, out[0].data_size);
            CHECK(memcmp(out[0].data + 4, cases[i].expected,
                         cases[i].expected_len) == 0,
                  "%s: payload mismatch", cases[i].label);
            CHECK(out[0].data[0] == 0 && out[0].data[1] == 0 &&
                      out[0].data[2] == 0x07 && out[0].data[3] == 0xE8,
                  "%s: response id", cases[i].label);
            printf("  %s ->", cases[i].label);
            {
                uint32_t k;
                for (k = 4u; k < out[0].data_size; k++) {
                    printf(" %02X", out[0].data[k]);
                }
            }
            printf("\n");
        }
    }

    /* --- UDS TesterPresent / session / unknown DID -------------------- */
    {
        PassthruMsg out[2];
        uint32_t out_count = 0u;
        static const uint8_t tp[] = {0x02u, 0x3Eu, 0x00u};
        static const uint8_t sess[] = {0x02u, 0x10u, 0x03u};
        static const uint8_t bad_did[] = {0x03u, 0x22u, 0x12u, 0x34u};

        send_uds_and_read_sf(ch, PROTOCOL_CAN, 0x7E0u, tp, sizeof(tp), out,
                             &out_count);
        CHECK(out[0].data_size == 7u && out[0].data[4] == 0x02u &&
                  out[0].data[5] == 0x7Eu && out[0].data[6] == 0x00u,
              "TesterPresent response");
        printf("  TesterPresent -> 7E 00\n");

        send_uds_and_read_sf(ch, PROTOCOL_CAN, 0x7E0u, sess, sizeof(sess), out,
                             &out_count);
        CHECK(out[0].data_size == 7u && out[0].data[4] == 0x02u &&
                  out[0].data[5] == 0x50u && out[0].data[6] == 0x03u,
              "session response");
        printf("  Session 0x03 -> 50 03\n");

        send_uds_and_read_sf(ch, PROTOCOL_CAN, 0x7E0u, bad_did, sizeof(bad_did),
                             out, &out_count);
        CHECK(out[0].data_size == 8u && out[0].data[4] == 0x03u &&
                  out[0].data[5] == 0x7Fu && out[0].data[6] == 0x22u &&
                  out[0].data[7] == 0x31u,
              "unknown DID NRC");
        printf("  Unknown DID -> 7F 22 31\n");
    }

    /* --- multi-frame tester request reassembly (FF + FC + CF) ---------- */
    {
        uint8_t ff[] = {0x10u, 0x0Au, 0x2Eu, 0xF1u, 0x99u,
                        0x01u, 0x02u, 0x03u};
        uint8_t cf[] = {0x21u, 0x04u, 0x05u, 0x06u, 0x07u};
        PassthruMsg out[2];
        uint32_t out_count = 0u;

        status = write_frame(ch, PROTOCOL_CAN, 0x7E0u, ff, sizeof(ff));
        CHECK(status == 0, "FF request write failed 0x%X", (unsigned)status);
        status = read_msgs(ch, out, &out_count, 8u, 100u);
        CHECK(status == 0 && out_count == 1u, "mock FC read status=0x%X count=%u",
              (unsigned)status, out_count);
        CHECK(out[0].data_size == 7u && out[0].data[4] == 0x30u &&
                  out[0].data[5] == 0x00u && out[0].data[6] == 0x00u,
              "mock FC mismatch");
        printf("  Tester multi-frame FF -> mock FC 30 00 00\n");

        status = write_frame(ch, PROTOCOL_CAN, 0x7E0u, cf, sizeof(cf));
        CHECK(status == 0, "CF request write failed 0x%X", (unsigned)status);
        status = read_msgs(ch, out, &out_count, 8u, 100u);
        CHECK(status == 0 && out_count == 1u, "CF response read status=0x%X",
              (unsigned)status);
        CHECK(out[0].data_size == 8u && out[0].data[4] == 0x03u &&
                  out[0].data[5] == 0x7Fu && out[0].data[6] == 0x2Eu &&
                  out[0].data[7] == 0x11u,
              "reassembled request NRC mismatch");
        printf("  Tester multi-frame CF -> 7F 2E 11 (reassembled 10 bytes)\n");
    }

    /* --- ISO15765 channel: FLOW_CONTROL_FILTER requirement + VIN ------ */
    status = PassThruConnect(dev, PROTOCOL_ISO15765, CAN_ID_BOTH, 500000u,
                             &ch2);
    CHECK(status == 0 && ch2 == 2u, "ISO15765 connect status=0x%X ch=%u",
          (unsigned)status, ch2);
    printf("PassThruConnect(ISO15765, 500000) -> channel %u\n", ch2);

    {
        uint8_t req[] = {0x03u, 0x22u, 0xF1u, 0x90u};
        uint8_t fc[] = {0x30u, 0x00u, 0x00u};
        PassthruMsg msg = make_msg(PROTOCOL_ISO15765, 0u, 0x7E0u, req,
                                   sizeof(req));
        uint32_t n = 1u;

        status = PassThruWriteMsgs(ch2, &msg, &n, 100u);
        CHECK(status == ERR_NO_FLOW_CONTROL && n == 0u,
              "ISO15765 write w/o filter status=0x%X n=%u", (unsigned)status,
              n);
        last_error(err, sizeof(err));
        CHECK(strstr(err, "FLOW_CONTROL_FILTER") != NULL,
              "unexpected no-flow-control error: %s", err);
        printf("ISO15765 write before filter -> 0x%02X, GetLastError: %s\n",
               (unsigned)status, err);

        status = read_msgs(ch2, msgs, &count, 8u, 100u);
        CHECK(status == ERR_BUFFER_EMPTY && count == 0u,
              "ISO15765 read w/o filter status=0x%X count=%u",
              (unsigned)status, count);

        /* install_flow_control_filter: mask=FFFFFFFF, pattern=rx_id, flow=tx_id */
        filter_msg = make_msg(PROTOCOL_ISO15765, 0u, 0xFFFFFFFFu, NULL, 0u);
        {
            PassthruMsg pattern =
                make_msg(PROTOCOL_ISO15765, 0u, 0x7E8u, NULL, 0u);
            PassthruMsg flow = make_msg(PROTOCOL_ISO15765, 0u, 0x7E0u, NULL, 0u);
            uint32_t filter_id = 0u;
            status = PassThruStartMsgFilter(ch2, FILTER_FLOW_CONTROL, &filter_msg,
                                            &pattern, &flow, &filter_id);
            CHECK(status == 0 && filter_id == 1u,
                  "StartMsgFilter status=0x%X id=%u", (unsigned)status,
                  filter_id);
            printf("PassThruStartMsgFilter(FLOW_CONTROL, rx=0x7E8, tx=0x7E0) -> "
                   "filter %u\n",
                   filter_id);
        }

        /* Block-size 1 flow control: one CF per tester FC frame. */
        n = 1u;
        status = PassThruWriteMsgs(ch2, &msg, &n, 100u);
        CHECK(status == 0 && n == 1u, "ISO15765 VIN write status=0x%X n=%u",
              (unsigned)status, n);
        status = read_msgs(ch2, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 1u, "ISO15765 FF read status=0x%X count=%u",
              (unsigned)status, count);
        CHECK(msgs[0].protocol_id == PROTOCOL_ISO15765,
              "ISO15765 msg protocol %u", msgs[0].protocol_id);
        CHECK(msgs[0].data[4] == 0x10u && msgs[0].data[5] == 0x14u,
              "ISO15765 FF mismatch");

        fc[1] = 0x01u; /* block size 1 */
        status = write_frame(ch2, PROTOCOL_ISO15765, 0x7E0u, fc, sizeof(fc));
        CHECK(status == 0, "ISO15765 FC write failed 0x%X", (unsigned)status);
        status = read_msgs(ch2, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 1u,
              "ISO15765 CF1 read status=0x%X count=%u", (unsigned)status,
              count);
        CHECK(msgs[0].data[4] == 0x21u, "ISO15765 CF1 PCI");
        status = read_msgs(ch2, msgs, &count, 8u, 100u);
        CHECK(status == ERR_TIMEOUT && count == 0u,
              "expected wait for next FC, status=0x%X count=%u",
              (unsigned)status, count);

        status = write_frame(ch2, PROTOCOL_ISO15765, 0x7E0u, fc, sizeof(fc));
        CHECK(status == 0, "ISO15765 second FC write failed 0x%X",
              (unsigned)status);
        status = read_msgs(ch2, msgs, &count, 8u, 100u);
        CHECK(status == 0 && count == 1u, "ISO15765 CF2 read status=0x%X count=%u",
              (unsigned)status, count);
        CHECK(msgs[0].data[4] == 0x22u, "ISO15765 CF2 PCI");
        hex_dump("ISO15765 CF2", msgs[0].data + 4, msgs[0].data_size - 4u);
        printf("ISO15765 block-size=1 transfer completed (2 CFs, 2 FCs)\n");

        /* Full block=0 VIN retest over ISO15765. */
        fc[1] = 0x00u;
        n = 1u;
        status = PassThruWriteMsgs(ch2, &msg, &n, 100u);
        CHECK(status == 0 && n == 1u, "ISO15765 VIN #2 write 0x%X",
              (unsigned)status);
        {
            PassthruMsg frames[3];
            uint32_t fcount = 0u;
            uint8_t assembled[64];
            uint32_t assembled_len = 0u;
            uint8_t vin[18];
            status = read_msgs(ch2, frames, &fcount, 8u, 100u);
            CHECK(status == 0 && fcount == 1u, "ISO15765 VIN #2 FF");
            status = write_frame(ch2, PROTOCOL_ISO15765, 0x7E0u, fc,
                                 sizeof(fc));
            CHECK(status == 0, "ISO15765 VIN #2 FC");
            status = read_msgs(ch2, frames + 1, &count, 7u, 100u);
            CHECK(status == 0 && count == 2u, "ISO15765 VIN #2 CFs count=%u",
                  count);
            fcount += count;
            CHECK(reassemble_responses(frames, fcount, assembled,
                                       sizeof(assembled), &assembled_len),
                  "ISO15765 reassembly");
            memcpy(vin, assembled + 3, 17u);
            vin[17] = '\0';
            CHECK(strcmp((const char *)vin, "VF112345678901234") == 0,
                  "ISO15765 VIN mismatch: %s", vin);
            printf("ISO15765 VIN = %s\n", vin);
        }

        status = PassThruStopMsgFilter(ch2, 1u);
        CHECK(status == 0, "StopMsgFilter status=0x%X", (unsigned)status);
        status = PassThruStopMsgFilter(ch2, 1u);
        CHECK(status == 0x16, "StopMsgFilter unknown id status=0x%X",
              (unsigned)status);
        n = 1u;
        status = PassThruWriteMsgs(ch2, &msg, &n, 100u);
        CHECK(status == ERR_NO_FLOW_CONTROL, "write after stop filter 0x%X",
              (unsigned)status);
        printf("PassThruStopMsgFilter -> no-flow-control gate restored\n");
    }

    /* --- Ioctl clear rx / ReadVersion / Disconnect -------------------- */
    {
        uint8_t req[] = {0x02u, 0x3Eu, 0x00u};
        char fw[64], dll[64], api[64];
        status = write_frame(ch, PROTOCOL_CAN, 0x7E0u, req, sizeof(req));
        CHECK(status == 0, "TP write before clear");
        status = PassThruIoctl(ch, 0x08u, NULL, NULL);
        CHECK(status == 0, "CLEAR_RX_BUFFER status=0x%X", (unsigned)status);
        status = read_msgs(ch, msgs, &count, 8u, 100u);
        CHECK(status == ERR_TIMEOUT && count == 0u,
              "read after clear status=0x%X count=%u", (unsigned)status, count);

        status = PassThruReadVersion(dev, fw, dll, api);
        CHECK(status == 0 && strcmp(fw, "mock-j2534 1.0") == 0 &&
                  strcmp(dll, "mock_j2534.dll") == 0 && strcmp(api, "04.04") == 0,
              "ReadVersion mismatch: %s / %s / %s", fw, dll, api);
        printf("PassThruReadVersion -> %s | %s | %s\n", fw, dll, api);
    }

    status = PassThruDisconnect(ch2);
    CHECK(status == 0, "disconnect ch2 status=0x%X", (unsigned)status);
    count = 0u;
    status = read_msgs(ch2, msgs, &count, 1u, 0u);
    CHECK(status == ERR_INVALID_CHANNEL, "read after disconnect 0x%X",
          (unsigned)status);
    status = PassThruDisconnect(ch);
    CHECK(status == 0, "disconnect ch status=0x%X", (unsigned)status);
    status = PassThruClose(dev);
    CHECK(status == 0, "close status=0x%X", (unsigned)status);
    status = PassThruClose(dev);
    CHECK(status == ERR_INVALID_DEVICE, "double close status=0x%X",
          (unsigned)status);
    last_error(err, sizeof(err));
    CHECK(strstr(err, "device") != NULL, "unexpected close error: %s", err);
    printf("PassThruDisconnect/Close -> invalid device on second close: %s\n",
           err);

    /* Reopen gets a fresh device id, proving state was cleaned up. */
    dev = 0u;
    status = PassThruOpen(NULL, &dev);
    CHECK(status == 0 && dev == 2u, "reopen status=0x%X dev=%u",
          (unsigned)status, dev);
    status = PassThruClose(dev);
    CHECK(status == 0, "final close");

    printf("ALL %d CHECKS PASSED\n", g_checks);
    return 0;
}
