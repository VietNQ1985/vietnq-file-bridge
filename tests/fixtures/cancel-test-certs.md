The three `cancel-test-*.der` files are public, localhost-only TLS test fixtures.
The private key is intentionally public and must never be used outside tests.
Only the cancellation test trusts this test root; production uses the same Mozilla
root collection as ureq. These fixtures are not included in installer payloads.
