#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
typedef struct HubClient HubClient;
typedef struct { uint8_t *data; size_t len; } HubBuffer;
typedef void (*HubReply)(void *context, HubBuffer value);
// Each accepted request copies its input and fires once on the serial worker.
// Free each callback result exactly once. Cancellation stops waiting, it cannot refund a job.
// Stop submitting before close. Call close off the callback thread; it joins all callbacks.
HubClient *hub_client_open(void);
bool hub_client_request(HubClient *, uint64_t number, const uint8_t *, size_t, HubReply, void *);
void hub_client_cancel(HubClient *, uint64_t number);
void hub_client_close(HubClient *);
void hub_buffer_free(HubBuffer);
// Blocking native composer facade, for a dedicated worker queue only.
bool hub_open_connections(void);
#if defined(__APPLE__)
// Optional local manuals. Resolve on a worker and free with hub_string_free.
char *hub_guide_directory(void);
#endif
char *hub_compose(const char *comma_separated_kinds, bool existing);
// Blocking SDK for enrolled editor processes. Never forward a native import response.
char *hub_agent_tools(void);
char *hub_agent_call(const char *request_json);
void hub_string_free(char *);
char *hub_inventory(bool audio, const uint8_t *, size_t);
// OVP only. A NULL receipt rechecks authorization, file digest and expiry.
// Supply the committed transaction id after a successful media import.
bool hub_intake(const char *offer, const char *receipt);
// Local manual lookup never starts the broker. Free both results with hub_string_free.
// Use hub_help on a worker queue. The restricted facade owns its model sessions.
char *hub_help_manual(const char *registry_json, const char *book_json, const char *query_json);
char *hub_help(const char *request_json);
