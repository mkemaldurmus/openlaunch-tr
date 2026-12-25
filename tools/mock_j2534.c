/*
 * mock_j2534.c - portable C11 in-memory SAE J2534 Pass-Thru mock.
 *
 * Purpose: give Windows CI (and local Linux host harnesses) a dependency-free
 * J2534-1 v04.04 style driver DLL with just enough ECU behaviour to exercise
 * the real openlaunch-cli `--j2534` transport path:
 *
 *   openlaunch-cli.exe read-vin renault 0 --j2534 C:\path\mock_j2534.dll
 *   openlaunch-cli.exe obd-status renault --j2534 C:\path\mock_j2534.dll
 *
 * ABI notes:
 *  - PASSTHRU_MSG matches crates/openlaunch-core/src/j2534.rs: six 32-bit
 *    fields followed by inline data[4128] (4152 bytes total). Windows
 *    `unsigned long` and uint32_t are both 32-bit; fixed-width types keep
 *    the layout identical on Linux.
 *  - Raw CAN frames are carried as 4-byte big-endian CAN id + payload bytes,
 *    with the payload itself holding an ISO-TP frame (PCI + data).
 *  - PassThruConnect takes ResourceStruct by value, matching the Rust FFI.
 *  - PassThruWriteMsgs takes (channel, msgs, num_msgs) exactly like the
 *    WinFns declaration in j2534.rs (classic J2534 04.04 also has a trailing
 *    Timeout argument; on x64 the extra argument is simply ignored, so the
 *    3-argument form is safe for this repo's host).
 *  - On Windows exports use __declspec(dllexport) with the x64 C calling
 *    convention (Rust's extern "system" equals the x64 C convention). On
 *    Linux the same functions are plain symbols for a direct host harness.
 *
 * Supported entry points: PassThruOpen, PassThruClose, PassThruConnect,
 * PassThruDisconnect, PassThruReadMsgs, PassThruWriteMsgs,
 * PassThruStartMsgFilter, PassThruStopMsgFilter, PassThruGetLastError,
 * PassThruIoctl (clear buffers/filters), PassThruReadVersion and a harmless
 * PassThruFreeMessage no-op.
 *
 * Mock ECU behaviour (11-bit CAN only; engine ECU 0x7E0 -> 0x7E8, functional
 * OBD 0x7DF -> 0x7E8):
 *   UDS 0x22 0xF1 0x90 -> 0x62 0xF1 0x90 + "VF112345678901234"
 *                         (20-byte payload: ISO-TP FF + 2 CFs after tester FC)
 *   UDS 0x3E 0x00       -> 0x7E 0x00 (0x3E 0x80 suppressed)
 *   UDS 0x10 0x01/02/03 -> 0x50 <subfunction>
 *   unknown UDS service -> 0x7F <sid> 0x11, unknown DID -> 0x7F 0x22 0x31
 *   OBD Mode 01 PID 0x00/0x20/0x40 -> supported-PID bitmaps
 *   OBD Mode 01 PID 0x01 -> monitor status: MIL off, 0 DTCs, spark ignition,
 *                           supported monitors complete
 *   OBD Mode 01 PID 0x05/0x0C/0x0D/0x10/0x42 -> coolant, RPM (780),
 *                           speed, MAF, control-module voltage (14.2 V)
 *   unknown OBD PID -> 0x7F 0x01 0x12
 *
 * Not a vehicle simulator: only the deterministic smoke-test responses above
 * are implemented (no writes, no DTC storage, no 29-bit ECU emulation).
 */

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
#define MOCK_EXPORT __declspec(dllexport)
#else
#define MOCK_EXPORT
#endif

/* ------------------------------------------------------------------------- */
/* J2534 constants (classic v04.04)                                          */
/* ------------------------------------------------------------------------- */

enum {
    J2534_STATUS_NOERROR = 0x00,
    J2534_ERR_NOT_SUPPORTED = 0x01,
    J2534_ERR_INVALID_CHANNEL_ID = 0x02,
    J2534_ERR_INVALID_PROTOCOL_ID = 0x03,
    J2534_ERR_NULL_PARAMETER = 0x04,
    J2534_ERR_INVALID_FLAGS = 0x06,
    J2534_ERR_DEVICE_NOT_CONNECTED = 0x08,
    J2534_ERR_TIMEOUT = 0x09,
    J2534_ERR_INVALID_MSG = 0x0A,
    J2534_ERR_EXCEEDED_LIMIT = 0x0C,
    J2534_ERR_BUFFER_EMPTY = 0x10,
    J2534_ERR_INVALID_IOCTL_ID = 0x0F,
    J2534_ERR_MSG_PROTOCOL_ID = 0x15,
    J2534_ERR_INVALID_FILTER_ID = 0x16,
    J2534_ERR_NO_FLOW_CONTROL = 0x17,
    J2534_ERR_INVALID_BAUDRATE = 0x19,
    J2534_ERR_INVALID_DEVICE_ID = 0x1A
};

#define MOCK_PROTOCOL_CAN 5u
#define MOCK_PROTOCOL_ISO15765 6u

#define MOCK_ISO15765_FRAME_PAD 0x00000040u
#define MOCK_ISO15765_ADDR_TYPE 0x00000080u
#define MOCK_CAN_29BIT_ID 0x00000100u
#define MOCK_CAN_ID_BOTH 0x00000800u
#define MOCK_ALLOWED_FLAGS                                                      \
    (MOCK_ISO15765_FRAME_PAD | MOCK_ISO15765_ADDR_TYPE | MOCK_CAN_29BIT_ID |    \
     MOCK_CAN_ID_BOTH)

#define MOCK_FILTER_PASS 1u
#define MOCK_FILTER_BLOCK 2u
#define MOCK_FILTER_FLOW_CONTROL 3u

enum {
    MOCK_IOCTL_CLEAR_TX_BUFFER = 0x07,
    MOCK_IOCTL_CLEAR_RX_BUFFER = 0x08,
    MOCK_IOCTL_CLEAR_MSG_FILTERS = 0x0A
};

/* Mock topology: one engine ECU that also answers functional OBD-II. */
#define MOCK_ECU_REQ_ID 0x7E0u
#define MOCK_OBD_FUNC_ID 0x7DFu
#define MOCK_ECU_RESP_ID 0x7E8u

#define MOCK_DATA_SIZE 4128u
#define MOCK_ERROR_LEN 256u
#define MOCK_MAX_DEVICES 4u
#define MOCK_MAX_CHANNELS 4u
#define MOCK_MAX_FILTERS 8u
#define MOCK_MAX_RX_FRAMES 640u
#define MOCK_MAX_FRAME_PAYLOAD 8u
#define MOCK_MAX_ISOTP_PAYLOAD 4096u

/* ------------------------------------------------------------------------- */
/* J2534 data structures (fixed-width to match Rust u32 / pointers)          */
/* ------------------------------------------------------------------------- */

typedef struct {
    uint32_t protocol_id;
    uint32_t rx_status;
    uint32_t tx_flags;
    uint32_t timestamp;
    uint32_t data_size;
    uint32_t extra_data_index;
    uint8_t data[MOCK_DATA_SIZE];
} PassthruMsg;

/* Linux has 64-bit unsigned long, so assert the Windows-compatible layout. */
#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
_Static_assert(sizeof(PassthruMsg) == 4152u,
               "PASSTHRU_MSG must be 24 header bytes + 4128 data bytes");
#endif
typedef char mock_passthru_msg_size_check[(sizeof(PassthruMsg) == 4152u) ? 1 : -1];

typedef struct {
    uint32_t connector;
    uint32_t num_resources;
    uint32_t *resources;
} ResourceStruct;

/* ------------------------------------------------------------------------- */
/* Internal mock state                                                       */
/* ------------------------------------------------------------------------- */

typedef struct {
    int in_use;
    uint32_t id;
    uint32_t channel_count;
} MockDevice;

typedef struct {
    int used;
    uint32_t id;
    uint32_t type;
    uint32_t mask_id;
    uint32_t pattern_id;
    uint32_t flow_id;
} MockFilter;

typedef struct {
    uint32_t id;
    uint8_t extended;
    uint8_t len;
    uint8_t data[MOCK_MAX_FRAME_PAYLOAD];
} RxFrame;

typedef struct {
    int in_use;
    uint32_t id;
    uint32_t device_id;
    uint32_t protocol_id;
    uint32_t flags;
    uint32_t baud;

    RxFrame rx_queue[MOCK_MAX_RX_FRAMES];
    uint32_t rx_head;
    uint32_t rx_count;

    int flow_filter_installed;
    uint32_t next_filter_id;
    MockFilter filters[MOCK_MAX_FILTERS];

    /*
     * Multi-frame ISO-TP response from the mock ECU to the tester. While
     * `active` is non-zero the first frame has been queued and the mock is
     * waiting for a tester flow-control (CTS) frame on `tx_id` before
     * queueing the next block of consecutive frames.
     */
    struct {
        int active;
        uint32_t rx_id;
        uint32_t tx_id;
        uint8_t payload[MOCK_MAX_ISOTP_PAYLOAD];
        uint32_t total;
        uint32_t offset;
        uint8_t next_seq;
        uint8_t block_size;
        uint8_t sent_in_block;
    } tx;

    /* Reassembly of a multi-frame ISO-TP request from the tester. */
    struct {
        int active;
        uint32_t request_id;
        uint32_t rx_id;
        uint8_t payload[MOCK_MAX_ISOTP_PAYLOAD];
        uint32_t total;
        uint32_t have;
        uint8_t next_seq;
    } rx_reasm;
} MockChannel;

static MockDevice g_devices[MOCK_MAX_DEVICES];
static MockChannel g_channels[MOCK_MAX_CHANNELS];
static uint32_t g_next_device_id = 1u;
static uint32_t g_next_channel_id = 1u;
static uint32_t g_tick = 0u;
static char g_last_error[MOCK_ERROR_LEN];

#ifdef _WIN32
static volatile LONG g_lock = 0;

static void mock_lock(void) {
    while (InterlockedExchange(&g_lock, 1) != 0) {
        Sleep(0);
    }
}

static void mock_unlock(void) {
    (void)InterlockedExchange(&g_lock, 0);
}
#else
static void mock_lock(void) {}
static void mock_unlock(void) {}
#endif

/* ------------------------------------------------------------------------- */
/* Last-error text helpers                                                   */
/* ------------------------------------------------------------------------- */

static void mock_err_clear(void) {
    g_last_error[0] = '\0';
}

static void mock_err_str(const char *text) {
    size_t len = 0;
    while (g_last_error[len] != '\0') {
        len++;
    }
    while (*text != '\0' && len + 1u < sizeof(g_last_error)) {
        g_last_error[len] = *text++;
        len++;
    }
    g_last_error[len] = '\0';
}

static void mock_err_u32(uint32_t value) {
    char digits[10];
    size_t n = 0;
    size_t len = 0;
    if (value == 0u) {
        mock_err_str("0");
        return;
    }
    while (value > 0u && n < sizeof(digits)) {
        digits[n++] = (char)('0' + (int)(value % 10u));
        value /= 10u;
    }
    while (g_last_error[len] != '\0') {
        len++;
    }
    while (n > 0 && len + 1u < sizeof(g_last_error)) {
        n--;
        g_last_error[len] = digits[n];
        len++;
    }
    g_last_error[len] = '\0';
}

static void mock_err_hex32(uint32_t value) {
    static const char hex[] = "0123456789ABCDEF";
    char digits[8];
    size_t i;
    size_t len;
    for (i = 0; i < 8u; i++) {
        digits[7u - i] = hex[(value >> (i * 4u)) & 0xFu];
    }
    mock_err_str("0x");
    len = 0;
    while (g_last_error[len] != '\0') {
        len++;
    }
    for (i = 0; i < 8u && len + 1u < sizeof(g_last_error); i++) {
        g_last_error[len] = digits[i];
        len++;
    }
    g_last_error[len] = '\0';
}

static void mock_err_begin(const char *text) {
    mock_err_clear();
    mock_err_str(text);
}

static void mock_err_invalid_channel(const char *func, uint32_t channel_id) {
    mock_err_begin(func);
    mock_err_str(": invalid channel ID ");
    mock_err_u32(channel_id);
}

static void mock_err_invalid_device(const char *func, uint32_t device_id) {
    mock_err_begin(func);
    mock_err_str(": invalid device ID ");
    mock_err_u32(device_id);
}

static void mock_err_nulls(const char *func, const char *what) {
    mock_err_begin(func);
    mock_err_str(": NULL pointer for ");
    mock_err_str(what);
}

/* ------------------------------------------------------------------------- */
/* Small helpers                                                             */
/* ------------------------------------------------------------------------- */

static uint32_t mock_be32(const uint8_t *p) {
    return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) |
           ((uint32_t)p[2] << 8) | (uint32_t)p[3];
}

static void mock_copy_out(char *dst, const char *src) {
    while (*src != '\0') {
        *dst++ = *src++;
    }
    *dst = '\0';
}

static void mock_reset_channel(MockChannel *ch) {
    memset(ch, 0, sizeof(*ch));
    ch->next_filter_id = 1u;
}

static MockDevice *mock_find_device(uint32_t device_id) {
    uint32_t i;
    for (i = 0; i < MOCK_MAX_DEVICES; i++) {
        if (g_devices[i].in_use && g_devices[i].id == device_id) {
            return &g_devices[i];
        }
    }
    return NULL;
}

static MockChannel *mock_find_channel(uint32_t channel_id) {
    uint32_t i;
    for (i = 0; i < MOCK_MAX_CHANNELS; i++) {
        if (g_channels[i].in_use && g_channels[i].id == channel_id) {
            return &g_channels[i];
        }
    }
    return NULL;
}

static int mock_frame_allowed(const MockChannel *ch, uint32_t can_id) {
    uint32_t i;
    int has_accept_filter = 0;

    for (i = 0; i < MOCK_MAX_FILTERS; i++) {
        const MockFilter *f = &ch->filters[i];
        int matches;
        if (!f->used) {
            continue;
        }
        matches = (can_id & f->mask_id) == (f->pattern_id & f->mask_id);
        if (f->type == MOCK_FILTER_BLOCK) {
            if (matches) {
                return 0;
            }
        } else if (f->type == MOCK_FILTER_PASS ||
                   f->type == MOCK_FILTER_FLOW_CONTROL) {
            has_accept_filter = 1;
            if (matches) {
                return 1;
            }
        }
    }
    if (has_accept_filter) {
        return 0;
    }
    if (ch->protocol_id == MOCK_PROTOCOL_ISO15765 &&
        !ch->flow_filter_installed) {
        return 0;
    }
    return 1;
}

static void mock_queue_frame(MockChannel *ch, uint32_t can_id,
                             const uint8_t *payload, uint32_t len) {
    RxFrame *slot;
    uint32_t i;
    if (len > MOCK_MAX_FRAME_PAYLOAD) {
        len = MOCK_MAX_FRAME_PAYLOAD;
    }
    if (!mock_frame_allowed(ch, can_id)) {
        return;
    }
    if (ch->rx_count >= MOCK_MAX_RX_FRAMES) {
        return;
    }
    slot = &ch->rx_queue[(ch->rx_head + ch->rx_count) % MOCK_MAX_RX_FRAMES];
    slot->id = can_id;
    slot->extended = (can_id > 0x7FFu) ? 1u : 0u;
    slot->len = (uint8_t)len;
    memset(slot->data, 0, sizeof(slot->data));
    for (i = 0; i < len; i++) {
        slot->data[i] = payload[i];
    }
    ch->rx_count++;
}

static int mock_dequeue_frame(MockChannel *ch, RxFrame *out) {
    if (ch->rx_count == 0u) {
        return 0;
    }
    *out = ch->rx_queue[ch->rx_head];
    ch->rx_head = (ch->rx_head + 1u) % MOCK_MAX_RX_FRAMES;
    ch->rx_count--;
    return 1;
}

/* ------------------------------------------------------------------------- */
/* Mock ECU / ISO-TP logic                                                   */
/* ------------------------------------------------------------------------- */

static void mock_start_response(MockChannel *ch, uint32_t req_id,
                                const uint8_t *payload, uint32_t len) {
    uint32_t i;
    ch->tx.active = 0;
    ch->tx.offset = 0u;
    ch->tx.total = 0u;
    if (len == 0u || len > MOCK_MAX_ISOTP_PAYLOAD) {
        return;
    }
    if (len <= 7u) {
        uint8_t frame[8];
        frame[0] = (uint8_t)len;
        for (i = 0; i < len; i++) {
            frame[1u + i] = payload[i];
        }
        mock_queue_frame(ch, MOCK_ECU_RESP_ID, frame, len + 1u);
        return;
    }
    /* Multi-frame: queue the First Frame, then wait for tester Flow Control. */
    memset(ch->tx.payload, 0, sizeof(ch->tx.payload));
    for (i = 0; i < len; i++) {
        ch->tx.payload[i] = payload[i];
    }
    ch->tx.rx_id = MOCK_ECU_RESP_ID;
    ch->tx.tx_id = req_id;
    ch->tx.total = len;
    ch->tx.offset = 6u;
    ch->tx.next_seq = 1u;
    ch->tx.block_size = 0u;
    ch->tx.sent_in_block = 0u;
    ch->tx.active = 1;
    {
        uint8_t ff[8];
        ff[0] = (uint8_t)(0x10u | ((len >> 8) & 0x0Fu));
        ff[1] = (uint8_t)(len & 0xFFu);
        for (i = 0; i < 6u; i++) {
            ff[2u + i] = payload[i];
        }
        mock_queue_frame(ch, MOCK_ECU_RESP_ID, ff, 8u);
    }
}

static uint32_t mock_negative(uint8_t *resp, uint8_t sid, uint8_t code) {
    resp[0] = 0x7Fu;
    resp[1] = sid;
    resp[2] = code;
    return 3u;
}

static uint32_t mock_handle_obd_mode01(const uint8_t *req, uint32_t req_len,
                                       uint8_t *resp) {
    static const uint8_t supported_pids[] = {0x88u, 0x19u, 0x00u, 0x01u};
    static const uint8_t pid_01_status[] = {0x00u, 0x07u, 0xE5u, 0x00u};
    uint8_t pid;
    if (req_len < 2u) {
        return mock_negative(resp, 0x01u, 0x13u);
    }
    pid = req[1];
    resp[0] = 0x41u;
    resp[1] = pid;
    switch (pid) {
    case 0x00u:
        /* Supported PIDs 0x01, 0x05, 0x0C, 0x0D, 0x10 and next range 0x20. */
        resp[2] = supported_pids[0];
        resp[3] = supported_pids[1];
        resp[4] = supported_pids[2];
        resp[5] = supported_pids[3];
        return 6u;
    case 0x01u:
        /* A: MIL off, 0 DTCs. B: spark ignition, 3 core monitors supported
         * and complete. C: catalyst/evap/O2/O2 heater/EGR supported.
         * D: all supported monitors complete. */
        resp[2] = pid_01_status[0];
        resp[3] = pid_01_status[1];
        resp[4] = pid_01_status[2];
        resp[5] = pid_01_status[3];
        return 6u;
    case 0x20u:
        /* Supported PIDs 0x21..0x40: PID 0x40 only (next/terminating range). */
        resp[2] = 0x00u;
        resp[3] = 0x00u;
        resp[4] = 0x00u;
        resp[5] = 0x01u;
        return 6u;
    case 0x40u:
        /* No PIDs 0x41..0x60 advertised. */
        resp[2] = 0x00u;
        resp[3] = 0x00u;
        resp[4] = 0x00u;
        resp[5] = 0x00u;
        return 6u;
    case 0x05u:
        /* Coolant temperature: A - 40 = 90 C. */
        resp[2] = 0x82u;
        return 3u;
    case 0x0Cu:
        /* Engine speed: (256A + B) / 4 = 0x0C30 / 4 = 780 rpm. */
        resp[2] = 0x0Cu;
        resp[3] = 0x30u;
        return 4u;
    case 0x0Du:
        /* Vehicle speed: 0 km/h. */
        resp[2] = 0x00u;
        return 3u;
    case 0x10u:
        /* MAF: (256A + B) / 100 = 250 / 100 = 2.5 g/s. */
        resp[2] = 0x00u;
        resp[3] = 0xFAu;
        return 4u;
    case 0x42u:
        /* Control module voltage: (256A + B) / 1000 = 14200 / 1000 = 14.2 V. */
        resp[2] = 0x37u;
        resp[3] = 0x78u;
        return 4u;
    default:
        return mock_negative(resp, 0x01u, 0x12u);
    }
}

static uint32_t mock_handle_uds(const uint8_t *req, uint32_t req_len,
                                uint8_t *resp) {
    static const char vin[] = "VF112345678901234";
    uint8_t sid = req[0];
    switch (sid) {
    case 0x22u: { /* ReadDataByIdentifier */
        uint16_t did;
        uint32_t i;
        if (req_len < 3u) {
            return mock_negative(resp, sid, 0x13u);
        }
        did = (uint16_t)(((uint16_t)req[1] << 8) | (uint16_t)req[2]);
        if (did != 0xF190u) {
            return mock_negative(resp, sid, 0x31u);
        }
        resp[0] = 0x62u;
        resp[1] = 0xF1u;
        resp[2] = 0x90u;
        for (i = 0; i < 17u; i++) {
            resp[3u + i] = (uint8_t)vin[i];
        }
        return 20u;
    }
    case 0x3Eu: /* TesterPresent */
        if (req_len < 2u) {
            return mock_negative(resp, sid, 0x13u);
        }
        if (req[1] == 0x80u) {
            return 0u; /* suppress positive response */
        }
        resp[0] = 0x7Eu;
        resp[1] = req[1];
        return 2u;
    case 0x10u: /* DiagnosticSessionControl */
        if (req_len < 2u) {
            return mock_negative(resp, sid, 0x13u);
        }
        if (req[1] == 0x01u || req[1] == 0x02u || req[1] == 0x03u) {
            resp[0] = 0x50u;
            resp[1] = req[1];
            return 2u;
        }
        return mock_negative(resp, sid, 0x12u);
    default:
        return mock_negative(resp, sid, 0x11u);
    }
}

static void mock_process_request(MockChannel *ch, uint32_t req_id,
                                 const uint8_t *req, uint32_t req_len) {
    uint8_t resp[512];
    uint32_t resp_len;
    uint32_t i;

    if (req_len == 0u) {
        return;
    }
    /* A new request supersedes any stale half-finished response. */
    ch->tx.active = 0;
    ch->tx.offset = 0u;
    ch->tx.total = 0u;

    for (i = 0; i < sizeof(resp); i++) {
        resp[i] = 0u;
    }
    if (req[0] == 0x01u) {
        resp_len = mock_handle_obd_mode01(req, req_len, resp);
    } else {
        resp_len = mock_handle_uds(req, req_len, resp);
    }
    if (resp_len == 0u) {
        return;
    }
    mock_start_response(ch, req_id, resp, resp_len);
}

static void mock_handle_flow_control(MockChannel *ch, const uint8_t *payload,
                                     uint32_t len) {
    uint8_t status;
    if (len < 3u) {
        return;
    }
    status = (uint8_t)(payload[0] & 0x0Fu);
    if (status == 0x00u) { /* Continue To Send */
        uint8_t block_size = payload[1];
        uint32_t sent = 0u;
        ch->tx.block_size = block_size;
        ch->tx.sent_in_block = 0u;
        while (ch->tx.offset < ch->tx.total &&
               (block_size == 0u || sent < (uint32_t)block_size)) {
            uint8_t frame[8];
            uint32_t chunk = ch->tx.total - ch->tx.offset;
            uint32_t i;
            if (chunk > 7u) {
                chunk = 7u;
            }
            frame[0] = (uint8_t)(0x20u | (ch->tx.next_seq & 0x0Fu));
            for (i = 0; i < chunk; i++) {
                frame[1u + i] = ch->tx.payload[ch->tx.offset + i];
            }
            mock_queue_frame(ch, ch->tx.rx_id, frame, chunk + 1u);
            ch->tx.offset += chunk;
            ch->tx.next_seq = (uint8_t)((ch->tx.next_seq + 1u) & 0x0Fu);
            sent++;
        }
        ch->tx.sent_in_block = (uint8_t)sent;
        if (ch->tx.offset >= ch->tx.total) {
            ch->tx.active = 0;
        }
        /* Otherwise stay active and wait for the next tester FC block. */
    } else if (status == 0x01u) {
        /* WAIT: keep waiting for a later CTS frame. */
    } else {
        /* OVERFLOW or invalid status: abort the transfer. */
        ch->tx.active = 0;
    }
}

static void mock_handle_can_frame(MockChannel *ch, uint32_t can_id,
                                  const uint8_t *payload, uint32_t len,
                                  uint32_t tx_flags) {
    uint8_t pci;
    (void)tx_flags;

    if (len == 0u) {
        return;
    }
    pci = (uint8_t)(payload[0] >> 4);
    if (pci == 0x3u) {
        /* Tester Flow Control frames belong to our in-flight response. */
        if (ch->tx.active && can_id == ch->tx.tx_id) {
            mock_handle_flow_control(ch, payload, len);
        }
        return;
    }
    if (can_id != MOCK_ECU_REQ_ID && can_id != MOCK_OBD_FUNC_ID) {
        return; /* no other ECUs are emulated */
    }
    if (pci == 0x0u) { /* Single Frame request */
        uint32_t sf_len = (uint32_t)(payload[0] & 0x0Fu);
        if (sf_len == 0u || sf_len + 1u > len) {
            return;
        }
        ch->rx_reasm.active = 0;
        mock_process_request(ch, can_id, &payload[1], sf_len);
    } else if (pci == 0x1u) { /* First Frame request */
        uint32_t total;
        uint32_t chunk;
        uint32_t i;
        if (len < 3u || ch->rx_reasm.active) {
            return;
        }
        total = (((uint32_t)(payload[0] & 0x0Fu)) << 8) | (uint32_t)payload[1];
        if (total == 0u || total > MOCK_MAX_ISOTP_PAYLOAD) {
            return;
        }
        chunk = len - 2u;
        if (chunk > total) {
            chunk = total;
        }
        if (total > 6u && chunk < 6u) {
            return; /* classic CAN first frame must carry 6 bytes */
        }
        ch->rx_reasm.active = 1;
        ch->rx_reasm.request_id = can_id;
        ch->rx_reasm.rx_id = MOCK_ECU_RESP_ID;
        ch->rx_reasm.total = total;
        ch->rx_reasm.have = chunk;
        ch->rx_reasm.next_seq = 1u;
        memset(ch->rx_reasm.payload, 0, sizeof(ch->rx_reasm.payload));
        for (i = 0; i < chunk; i++) {
            ch->rx_reasm.payload[i] = payload[2u + i];
        }
        if (chunk >= total) {
            ch->rx_reasm.active = 0;
            mock_process_request(ch, can_id, ch->rx_reasm.payload, total);
        } else {
            uint8_t fc[3];
            fc[0] = 0x30u; /* CTS, block size 0 (send all), STmin 0 */
            fc[1] = 0x00u;
            fc[2] = 0x00u;
            mock_queue_frame(ch, ch->rx_reasm.rx_id, fc, 3u);
        }
    } else if (pci == 0x2u) { /* Consecutive Frame request */
        uint32_t chunk;
        uint32_t i;
        if (!ch->rx_reasm.active || can_id != ch->rx_reasm.request_id) {
            return;
        }
        if ((uint32_t)(payload[0] & 0x0Fu) != (uint32_t)ch->rx_reasm.next_seq) {
            ch->rx_reasm.active = 0;
            return;
        }
        chunk = len - 1u;
        if (chunk > ch->rx_reasm.total - ch->rx_reasm.have) {
            chunk = ch->rx_reasm.total - ch->rx_reasm.have;
        }
        for (i = 0; i < chunk; i++) {
            ch->rx_reasm.payload[ch->rx_reasm.have + i] = payload[1u + i];
        }
        ch->rx_reasm.have += chunk;
        ch->rx_reasm.next_seq =
            (uint8_t)((ch->rx_reasm.next_seq + 1u) & 0x0Fu);
        if (ch->rx_reasm.have >= ch->rx_reasm.total) {
            uint32_t total = ch->rx_reasm.total;
            ch->rx_reasm.active = 0;
            mock_process_request(ch, can_id, ch->rx_reasm.payload, total);
        }
    }
    /* pci == 0x4..0xF is not valid classical ISO-TP; ignore it. */
}

/* ------------------------------------------------------------------------- */
/* Internal API implementations (called with mock_lock held)                 */
/* ------------------------------------------------------------------------- */

static int32_t mock_open(const char *name, uint32_t *device_id) {
    uint32_t i;
    (void)name;
    if (device_id == NULL) {
        mock_err_nulls("PassThruOpen", "device ID");
        return J2534_ERR_NULL_PARAMETER;
    }
    for (i = 0; i < MOCK_MAX_DEVICES; i++) {
        if (!g_devices[i].in_use) {
            uint32_t id = g_next_device_id++;
            if (g_next_device_id == 0u) {
                g_next_device_id = 1u;
            }
            g_devices[i].in_use = 1;
            g_devices[i].id = id;
            g_devices[i].channel_count = 0u;
            *device_id = id;
            mock_err_clear();
            return J2534_STATUS_NOERROR;
        }
    }
    mock_err_begin("PassThruOpen: too many open mock devices (max ");
    mock_err_u32(MOCK_MAX_DEVICES);
    mock_err_str(")");
    return J2534_ERR_EXCEEDED_LIMIT;
}

static int32_t mock_close(uint32_t device_id) {
    MockDevice *dev = mock_find_device(device_id);
    uint32_t i;
    if (dev == NULL) {
        mock_err_invalid_device("PassThruClose", device_id);
        return J2534_ERR_INVALID_DEVICE_ID;
    }
    for (i = 0; i < MOCK_MAX_CHANNELS; i++) {
        if (g_channels[i].in_use && g_channels[i].device_id == device_id) {
            mock_reset_channel(&g_channels[i]);
        }
    }
    memset(dev, 0, sizeof(*dev));
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

static int32_t mock_connect(uint32_t device_id, uint32_t protocol_id,
                            uint32_t flags, uint32_t baud,
                            ResourceStruct resources, uint32_t *channel_id) {
    MockDevice *dev;
    uint32_t i;
    if (channel_id == NULL) {
        mock_err_nulls("PassThruConnect", "channel ID");
        return J2534_ERR_NULL_PARAMETER;
    }
    dev = mock_find_device(device_id);
    if (dev == NULL) {
        mock_err_invalid_device("PassThruConnect", device_id);
        return J2534_ERR_INVALID_DEVICE_ID;
    }
    if (protocol_id != MOCK_PROTOCOL_CAN &&
        protocol_id != MOCK_PROTOCOL_ISO15765) {
        mock_err_begin("PassThruConnect: unsupported protocol ID ");
        mock_err_u32(protocol_id);
        mock_err_str(" (mock supports CAN=5, ISO15765=6)");
        return J2534_ERR_INVALID_PROTOCOL_ID;
    }
    if ((flags & ~MOCK_ALLOWED_FLAGS) != 0u) {
        mock_err_begin("PassThruConnect: unsupported flags ");
        mock_err_hex32(flags);
        return J2534_ERR_INVALID_FLAGS;
    }
    if (baud != 125000u && baud != 250000u && baud != 500000u &&
        baud != 1000000u) {
        mock_err_begin("PassThruConnect: unsupported CAN baud rate ");
        mock_err_u32(baud);
        mock_err_str(" (supported: 125000, 250000, 500000, 1000000)");
        return J2534_ERR_INVALID_BAUDRATE;
    }
    if (resources.num_resources > 0u && resources.resources == NULL) {
        mock_err_begin("PassThruConnect: ResourceStruct num_resources=");
        mock_err_u32(resources.num_resources);
        mock_err_str(" but resources pointer is NULL");
        return J2534_ERR_NULL_PARAMETER;
    }
    for (i = 0; i < MOCK_MAX_CHANNELS; i++) {
        if (!g_channels[i].in_use) {
            MockChannel *ch = &g_channels[i];
            uint32_t id = g_next_channel_id++;
            if (g_next_channel_id == 0u) {
                g_next_channel_id = 1u;
            }
            mock_reset_channel(ch);
            ch->in_use = 1;
            ch->id = id;
            ch->device_id = device_id;
            ch->protocol_id = protocol_id;
            ch->flags = flags;
            ch->baud = baud;
            dev->channel_count++;
            *channel_id = id;
            mock_err_clear();
            return J2534_STATUS_NOERROR;
        }
    }
    mock_err_begin("PassThruConnect: no free mock channel slots (max ");
    mock_err_u32(MOCK_MAX_CHANNELS);
    mock_err_str(")");
    return J2534_ERR_EXCEEDED_LIMIT;
}

static int32_t mock_disconnect(uint32_t channel_id) {
    MockChannel *ch = mock_find_channel(channel_id);
    MockDevice *dev;
    if (ch == NULL) {
        mock_err_invalid_channel("PassThruDisconnect", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    dev = mock_find_device(ch->device_id);
    if (dev != NULL && dev->channel_count > 0u) {
        dev->channel_count--;
    }
    mock_reset_channel(ch);
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

static int32_t mock_read_msgs(uint32_t channel_id, PassthruMsg *msgs,
                              uint32_t *num_msgs, uint32_t timeout_ms) {
    MockChannel *ch;
    uint32_t max;
    uint32_t copied = 0u;
    (void)timeout_ms;

    if (num_msgs == NULL) {
        mock_err_nulls("PassThruReadMsgs", "message count");
        return J2534_ERR_NULL_PARAMETER;
    }
    ch = mock_find_channel(channel_id);
    if (ch == NULL) {
        *num_msgs = 0u;
        mock_err_invalid_channel("PassThruReadMsgs", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    if (msgs == NULL) {
        *num_msgs = 0u;
        mock_err_nulls("PassThruReadMsgs", "message buffer");
        return J2534_ERR_NULL_PARAMETER;
    }
    max = *num_msgs;
    if (max == 0u) {
        mock_err_clear();
        return J2534_STATUS_NOERROR;
    }
    if (ch->protocol_id == MOCK_PROTOCOL_ISO15765 &&
        !ch->flow_filter_installed) {
        *num_msgs = 0u;
        mock_err_begin(
            "PassThruReadMsgs: ISO15765 channel has no FLOW_CONTROL_FILTER");
        return J2534_ERR_BUFFER_EMPTY;
    }
    while (copied < max && ch->rx_count > 0u) {
        RxFrame fr;
        PassthruMsg *out;
        uint8_t i;
        if (!mock_dequeue_frame(ch, &fr)) {
            break;
        }
        out = &msgs[copied];
        memset(out, 0, sizeof(*out));
        out->protocol_id = ch->protocol_id;
        out->rx_status = 0u;
        out->tx_flags = (fr.extended != 0u) ? MOCK_CAN_29BIT_ID : 0u;
        g_tick++;
        out->timestamp = g_tick;
        out->data_size = 4u + (uint32_t)fr.len;
        out->extra_data_index = out->data_size;
        out->data[0] = (uint8_t)((fr.id >> 24) & 0xFFu);
        out->data[1] = (uint8_t)((fr.id >> 16) & 0xFFu);
        out->data[2] = (uint8_t)((fr.id >> 8) & 0xFFu);
        out->data[3] = (uint8_t)(fr.id & 0xFFu);
        for (i = 0; i < fr.len; i++) {
            out->data[4u + i] = fr.data[i];
        }
        copied++;
    }
    *num_msgs = copied;
    if (copied == 0u) {
        mock_err_begin("PassThruReadMsgs: timeout / receive buffer empty");
        return J2534_ERR_TIMEOUT;
    }
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

static int32_t mock_write_msgs(uint32_t channel_id, const PassthruMsg *msgs,
                               uint32_t *num_msgs) {
    MockChannel *ch;
    uint32_t count;
    uint32_t i;

    if (num_msgs == NULL) {
        mock_err_nulls("PassThruWriteMsgs", "message count");
        return J2534_ERR_NULL_PARAMETER;
    }
    ch = mock_find_channel(channel_id);
    if (ch == NULL) {
        *num_msgs = 0u;
        mock_err_invalid_channel("PassThruWriteMsgs", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    if (msgs == NULL) {
        *num_msgs = 0u;
        mock_err_nulls("PassThruWriteMsgs", "message buffer");
        return J2534_ERR_NULL_PARAMETER;
    }
    if (ch->protocol_id == MOCK_PROTOCOL_ISO15765 &&
        !ch->flow_filter_installed) {
        *num_msgs = 0u;
        mock_err_begin(
            "PassThruWriteMsgs: ISO15765 channel requires a "
            "FLOW_CONTROL_FILTER before transmitting");
        return J2534_ERR_NO_FLOW_CONTROL;
    }
    count = *num_msgs;
    for (i = 0; i < count; i++) {
        const PassthruMsg *m = &msgs[i];
        uint32_t can_id;
        uint32_t payload_len;

        if (m->protocol_id != ch->protocol_id) {
            *num_msgs = i;
            mock_err_begin("PassThruWriteMsgs: message ");
            mock_err_u32(i);
            mock_err_str(" protocol ID ");
            mock_err_u32(m->protocol_id);
            mock_err_str(" does not match channel protocol ");
            mock_err_u32(ch->protocol_id);
            return J2534_ERR_MSG_PROTOCOL_ID;
        }
        if (m->data_size < 5u ||
            m->data_size > 4u + MOCK_MAX_FRAME_PAYLOAD) {
            *num_msgs = i;
            mock_err_begin("PassThruWriteMsgs: message ");
            mock_err_u32(i);
            mock_err_str(" has invalid data_size ");
            mock_err_u32(m->data_size);
            mock_err_str(
                " (expected 4-byte CAN ID + 1..8 payload bytes)");
            return J2534_ERR_INVALID_MSG;
        }
        can_id = mock_be32(m->data);
        payload_len = m->data_size - 4u;
        mock_handle_can_frame(ch, can_id, &m->data[4], payload_len,
                              m->tx_flags);
    }
    *num_msgs = count;
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

static int32_t mock_start_msg_filter(uint32_t channel_id, uint32_t filter_type,
                                     const PassthruMsg *mask,
                                     const PassthruMsg *pattern,
                                     const PassthruMsg *flow,
                                     uint32_t *filter_id) {
    MockChannel *ch = mock_find_channel(channel_id);
    MockFilter *slot = NULL;
    uint32_t i;
    uint32_t id;

    if (ch == NULL) {
        mock_err_invalid_channel("PassThruStartMsgFilter", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    if (mask == NULL || pattern == NULL || filter_id == NULL) {
        mock_err_nulls("PassThruStartMsgFilter",
                       "mask, pattern or filter ID");
        return J2534_ERR_NULL_PARAMETER;
    }
    if (filter_type != MOCK_FILTER_PASS && filter_type != MOCK_FILTER_BLOCK &&
        filter_type != MOCK_FILTER_FLOW_CONTROL) {
        mock_err_begin("PassThruStartMsgFilter: unsupported filter type ");
        mock_err_u32(filter_type);
        return J2534_ERR_INVALID_FLAGS;
    }
    if (filter_type == MOCK_FILTER_FLOW_CONTROL) {
        if (flow == NULL) {
            mock_err_nulls("PassThruStartMsgFilter",
                           "flow control message");
            return J2534_ERR_NULL_PARAMETER;
        }
        if (ch->protocol_id != MOCK_PROTOCOL_ISO15765) {
            mock_err_begin(
                "PassThruStartMsgFilter: FLOW_CONTROL_FILTER requires an "
                "ISO15765 channel");
            return J2534_ERR_INVALID_FLAGS;
        }
    }
    if (mask->data_size < 4u || pattern->data_size < 4u ||
        (filter_type == MOCK_FILTER_FLOW_CONTROL && flow->data_size < 4u)) {
        mock_err_begin(
            "PassThruStartMsgFilter: filter messages need at least a "
            "4-byte CAN ID");
        return J2534_ERR_INVALID_MSG;
    }
    for (i = 0; i < MOCK_MAX_FILTERS; i++) {
        if (!ch->filters[i].used) {
            slot = &ch->filters[i];
            break;
        }
    }
    if (slot == NULL) {
        mock_err_begin("PassThruStartMsgFilter: filter table full (max ");
        mock_err_u32(MOCK_MAX_FILTERS);
        mock_err_str(")");
        return J2534_ERR_EXCEEDED_LIMIT;
    }
    id = ch->next_filter_id++;
    if (ch->next_filter_id == 0u) {
        ch->next_filter_id = 1u;
    }
    memset(slot, 0, sizeof(*slot));
    slot->used = 1;
    slot->id = id;
    slot->type = filter_type;
    slot->mask_id = mock_be32(mask->data);
    slot->pattern_id = mock_be32(pattern->data);
    slot->flow_id = (flow != NULL && flow->data_size >= 4u)
                        ? mock_be32(flow->data)
                        : 0u;
    if (filter_type == MOCK_FILTER_FLOW_CONTROL) {
        ch->flow_filter_installed = 1;
    }
    *filter_id = id;
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

static int32_t mock_stop_msg_filter(uint32_t channel_id, uint32_t filter_id) {
    MockChannel *ch = mock_find_channel(channel_id);
    uint32_t i;

    if (ch == NULL) {
        mock_err_invalid_channel("PassThruStopMsgFilter", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    for (i = 0; i < MOCK_MAX_FILTERS; i++) {
        if (ch->filters[i].used && ch->filters[i].id == filter_id) {
            uint32_t type = ch->filters[i].type;
            ch->filters[i].used = 0;
            if (type == MOCK_FILTER_FLOW_CONTROL) {
                uint32_t j;
                int any = 0;
                for (j = 0; j < MOCK_MAX_FILTERS; j++) {
                    if (ch->filters[j].used &&
                        ch->filters[j].type == MOCK_FILTER_FLOW_CONTROL) {
                        any = 1;
                    }
                }
                ch->flow_filter_installed = any;
            }
            mock_err_clear();
            return J2534_STATUS_NOERROR;
        }
    }
    mock_err_begin("PassThruStopMsgFilter: invalid filter ID ");
    mock_err_u32(filter_id);
    mock_err_str(" on channel ");
    mock_err_u32(channel_id);
    return J2534_ERR_INVALID_FILTER_ID;
}

static int32_t mock_ioctl(uint32_t channel_id, uint32_t ioctl_id,
                          const void *input, void *output) {
    MockChannel *ch = mock_find_channel(channel_id);
    (void)input;
    (void)output;

    if (ch == NULL) {
        mock_err_invalid_channel("PassThruIoctl", channel_id);
        return J2534_ERR_INVALID_CHANNEL_ID;
    }
    switch (ioctl_id) {
    case MOCK_IOCTL_CLEAR_TX_BUFFER:
        ch->tx.active = 0;
        ch->tx.offset = 0u;
        ch->tx.total = 0u;
        mock_err_clear();
        return J2534_STATUS_NOERROR;
    case MOCK_IOCTL_CLEAR_RX_BUFFER:
        ch->rx_head = 0u;
        ch->rx_count = 0u;
        ch->rx_reasm.active = 0;
        mock_err_clear();
        return J2534_STATUS_NOERROR;
    case MOCK_IOCTL_CLEAR_MSG_FILTERS:
        memset(ch->filters, 0, sizeof(ch->filters));
        ch->flow_filter_installed = 0;
        ch->next_filter_id = 1u;
        mock_err_clear();
        return J2534_STATUS_NOERROR;
    default:
        mock_err_begin("PassThruIoctl: unsupported ioctl ID ");
        mock_err_hex32(ioctl_id);
        return J2534_ERR_INVALID_IOCTL_ID;
    }
}

static int32_t mock_read_version(uint32_t device_id, char *firmware,
                                 char *dll, char *api) {
    if (mock_find_device(device_id) == NULL) {
        mock_err_invalid_device("PassThruReadVersion", device_id);
        return J2534_ERR_INVALID_DEVICE_ID;
    }
    if (firmware == NULL || dll == NULL || api == NULL) {
        mock_err_nulls("PassThruReadVersion",
                       "version output string");
        return J2534_ERR_NULL_PARAMETER;
    }
    mock_copy_out(firmware, "mock-j2534 1.0");
    mock_copy_out(dll, "mock_j2534.dll");
    mock_copy_out(api, "04.04");
    mock_err_clear();
    return J2534_STATUS_NOERROR;
}

/* ------------------------------------------------------------------------- */
/* Exported J2534 entry points                                               */
/* ------------------------------------------------------------------------- */

MOCK_EXPORT int32_t PassThruOpen(const char *name, uint32_t *device_id) {
    int32_t status;
    mock_lock();
    status = mock_open(name, device_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruClose(uint32_t device_id) {
    int32_t status;
    mock_lock();
    status = mock_close(device_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruConnect(uint32_t device_id, uint32_t protocol_id,
                                    uint32_t flags, uint32_t baud,
                                    ResourceStruct resources,
                                    uint32_t *channel_id) {
    int32_t status;
    mock_lock();
    status = mock_connect(device_id, protocol_id, flags, baud, resources,
                          channel_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruDisconnect(uint32_t channel_id) {
    int32_t status;
    mock_lock();
    status = mock_disconnect(channel_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruReadMsgs(uint32_t channel_id, PassthruMsg *msgs,
                                     uint32_t *num_msgs, uint32_t timeout_ms) {
    int32_t status;
    mock_lock();
    status = mock_read_msgs(channel_id, msgs, num_msgs, timeout_ms);
    mock_unlock();
#ifdef _WIN32
    if (status == J2534_ERR_TIMEOUT && timeout_ms > 0u) {
        /* Emulate a blocking wait without holding the mock lock. */
        Sleep(timeout_ms > 1000u ? 1000u : timeout_ms);
    }
#endif
    return status;
}

MOCK_EXPORT int32_t PassThruWriteMsgs(uint32_t channel_id,
                                      const PassthruMsg *msgs,
                                      uint32_t *num_msgs) {
    int32_t status;
    mock_lock();
    status = mock_write_msgs(channel_id, msgs, num_msgs);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruStartMsgFilter(uint32_t channel_id,
                                           uint32_t filter_type,
                                           const PassthruMsg *mask,
                                           const PassthruMsg *pattern,
                                           const PassthruMsg *flow,
                                           uint32_t *filter_id) {
    int32_t status;
    mock_lock();
    status = mock_start_msg_filter(channel_id, filter_type, mask, pattern,
                                   flow, filter_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruStopMsgFilter(uint32_t channel_id,
                                          uint32_t filter_id) {
    int32_t status;
    mock_lock();
    status = mock_stop_msg_filter(channel_id, filter_id);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruGetLastError(char *description) {
    int32_t status;
    mock_lock();
    if (description == NULL) {
        mock_err_nulls("PassThruGetLastError", "description buffer");
        status = J2534_ERR_NULL_PARAMETER;
    } else {
        mock_copy_out(description, g_last_error);
        status = J2534_STATUS_NOERROR;
    }
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruIoctl(uint32_t channel_id, uint32_t ioctl_id,
                                  const void *input, void *output) {
    int32_t status;
    mock_lock();
    status = mock_ioctl(channel_id, ioctl_id, input, output);
    mock_unlock();
    return status;
}

MOCK_EXPORT int32_t PassThruReadVersion(uint32_t device_id, char *firmware,
                                        char *dll, char *api) {
    int32_t status;
    mock_lock();
    status = mock_read_version(device_id, firmware, dll, api);
    mock_unlock();
    return status;
}

/*
 * Not part of classic J2534-1 v04.04 (this mock never hands out heap-owned
 * messages), but harmless to export for hosts that probe for the symbol.
 */
MOCK_EXPORT int32_t PassThruFreeMessage(PassthruMsg *msg) {
    (void)msg;
    mock_lock();
    mock_err_clear();
    mock_unlock();
    return J2534_STATUS_NOERROR;
}
