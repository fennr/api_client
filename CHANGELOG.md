# Changelog

## [0.2.2](https://github.com/fennr/api_client/compare/v0.2.1...v0.2.2) (2026-12-11)

### Bug Fixes

* join the endpoint path to the base address once ([4ca98dd](https://github.com/fennr/api_client/commit/4ca98dd5295faf92db69dde10ae7edd14ef3386f))
* keep saved password when choosing session-only storage ([dcc2555](https://github.com/fennr/api_client/commit/dcc2555712e2a9de377751e9d2c15df89f782163))
* keep the error message readable ([f482406](https://github.com/fennr/api_client/commit/f482406ffc5f03b936c2aee8d2623df06e971b90))
* make the access key cache reliable ([bbfae81](https://github.com/fennr/api_client/commit/bbfae81e10223272d76b1126dfc4c091be115866))
* mask credentials in debug output ([36aed2b](https://github.com/fennr/api_client/commit/36aed2b0fd68d764fa4ae0555f6e5e820c0e61f0))
* refresh the access key after an unauthorized response ([e723dbe](https://github.com/fennr/api_client/commit/e723dbe1e6f09e36e8fe4cf88f66db8e8288689c))

### Performance Improvements

* cache the parsed config until the file changes ([af52362](https://github.com/fennr/api_client/commit/af5236265316039fe20ed5bdfd3ad290ad2c2410))
* keep keychain and config I/O off the async executor ([409dfdc](https://github.com/fennr/api_client/commit/409dfdc8d854cd7bc1ba137c65e8e226959f887d))

## [0.2.1](https://github.com/fennr/api_client/compare/v0.2.0...v0.2.1) (2026-12-10)

### Bug Fixes

* format response JSON and preserve request panel state ([60b3de7](https://github.com/fennr/api_client/commit/60b3de7d7f7f5e52cf538c192b6934449ffd66d0))

## [0.2.0](https://github.com/fennr/api_client/compare/v0.1.3...v0.2.0) (2026-12-10)

### Features

* compact UI and system keychain credentials ([b87e995](https://github.com/fennr/api_client/commit/b87e995d546059478783fa0ebd00c417dd6c2552))

## [0.1.3](https://github.com/fennr/api_client/compare/0.1.1...v0.1.3) (2025-08-09)

### Bug Fixes

* **front:** change credinform request ([b382822](https://github.com/fennr/api_client/commit/b3828222fc7a9d52843c97f12a5537c1be58c7cd))
* **github:** Bun install ([1f1b690](https://github.com/fennr/api_client/commit/1f1b690c183a5b73b68b7b463c9ad162665d2ea8))
* **tauri:** Changed identifier ([87cc0d3](https://github.com/fennr/api_client/commit/87cc0d3b86857ad89c47c7995f2798be894fbcc8))
## [0.1.0](https://github.com/fennr/api_client/compare/63ceb6ee94ec40bfd04472caae23d0d7f99712b9...0.1.0) (2024-12-26)

### Features

* **front:** Added jsoneditor ([7e0657c](https://github.com/fennr/api_client/commit/7e0657c500744b0e3650ac4b819f6bc279976841))
* **front:** Added Search Company ([c7bbd2a](https://github.com/fennr/api_client/commit/c7bbd2ac97adb8ddac008bb164567ec3e4060878))
* **front:** Added selector ([26a524f](https://github.com/fennr/api_client/commit/26a524f57ff0955678ecf9814cad0f007445d579))
* **front:** Better elements style ([07b00f5](https://github.com/fennr/api_client/commit/07b00f5d7d71fffb2f5d4b6a8cc51d966d1517b1))
* **sources:** Added sources ([9a65122](https://github.com/fennr/api_client/commit/9a651228bac9daa86e7660910a914bb57e24ce76))
* **tauri:** Added auth ([cbfbabd](https://github.com/fennr/api_client/commit/cbfbabdba3f057f20f7e25125a23e1c34104ae83))
* **tauri:** Added fs ([63ceb6e](https://github.com/fennr/api_client/commit/63ceb6ee94ec40bfd04472caae23d0d7f99712b9))

### Bug Fixes

* **config:** Changed toml to yaml ([3047df7](https://github.com/fennr/api_client/commit/3047df744a1f20aacc042f0d2a2450300549caa8))
* **sources:** Better types ([c87dcc8](https://github.com/fennr/api_client/commit/c87dcc84f9426b6bbf489f688f25a0abff83c652))
