# webdex

A router for headless browsers: give it a URL and it picks the lightest engine
that can actually read the page, under a memory cap.

Instead of launching Chromium for every page (hundreds of megabytes each),
webdex looks at the page and chooses among four engines, from lightest to
heaviest:

| Engine | Role |
| --- | --- |
| [tinybrowser](https://github.com/tinybrowser-dev/tinybrowser) | smallest footprint, simple pages |
| [Lightpanda](https://github.com/lightpanda-io/browser) | mature light engine, JavaScript without rendering |
| [Obscura](https://github.com/h4ckf0r0day/obscura) | real JavaScript plus on-demand rendering |
| Chrome headless shell | last resort for pages the light engines cannot read |

Every attempt is measured: webdex watches the whole process tree and reports
peak memory and elapsed time, and it stops an engine that goes over the budget
(default 256 MB) and retries once on the next heavier engine.

## Status

Early. The first milestone is a CLI and an MCP server that read one page and
report which engine was used, how much memory it cost and how long it took.

## License

MIT. See [LICENSE](LICENSE).

webdex drives other projects as separate processes; it does not link or
redistribute their code. Each engine keeps its own license (tinybrowser MIT,
Obscura Apache-2.0, Lightpanda AGPL-3.0, Chrome BSD).
