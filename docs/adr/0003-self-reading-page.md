# ADR-0003: The page reads its own bytes to unpack the payload

**Status:** Accepted, 2026-12-17. Amends rule 1 of the concept ("no network requests").

## Context

The game ships as one HTML file. Compressed wasm and JS are binary. Embedding them as
base64 costs a third more bytes, and inline binary in a `<script>` breaks HTML parsing.

## Decision

The compressed payload is appended raw after a `<plaintext style=display:none>` tag, which
makes the HTML parser treat everything after it as hidden text. A boot script of about
300 bytes then:

1. fetches the page's own URL (`fetch('')`),
2. takes the last N bytes (N is written into the boot script by the build),
3. inflates them with the browser's `DecompressionStream('deflate-raw')`,
4. runs the JS part with the wasm bytes as its argument.

The only network request allowed is this one, to the page itself.

## Consequences

- The page must be served over HTTP(S). Opening it as a `file://` URL does not work, which
  was unreliable on Android anyway.
- Servers must deliver the file unchanged. Transfer compression (gzip, brotli) is fine
  because `fetch` decodes it.
- Deflate is weaker than a context-mixing packer. A custom unpacker can replace step 3 once
  the payload is big enough to pay for it (about 20 KB, see the concept).
