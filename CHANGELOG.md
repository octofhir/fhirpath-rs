## [0.5.19](https://github.com/octofhir/fhirpath-rs/compare/v0.5.18...v0.5.19) (2026-12-29)

- Make Tokio and table rendering optional, reuse document URLs and adopt FHIRSchema 0.4.5 ([e49fc66](https://github.com/octofhir/fhirpath-rs/commit/e49fc66c9e8f27e9bf6be8ee50356d2437e5dab5))
- deps(deps): bump quick-xml from 0.42.0 to 0.43.0 ([752a415](https://github.com/octofhir/fhirpath-rs/commit/752a415bb8077c2201aeb3b0e21336468dc567a3))
- deps(deps): bump smallvec from 1.16.4 to 1.16.7 ([6659bd8](https://github.com/octofhir/fhirpath-rs/commit/6659bd857d6205d9a60595c42d8332f698cd471d))
- deps(deps): bump reedline from 0.53.0 to 0.54.0 ([c55b131](https://github.com/octofhir/fhirpath-rs/commit/c55b131eab7f71df8f94244dd1a35ca40bcc3802))
- deps(deps): bump tokio from 1.54.1 to 1.55.0 ([23403c1](https://github.com/octofhir/fhirpath-rs/commit/23403c19aa0fb66f97dd53e02899730af94863dd))
- deps(deps): bump uuid from 1.29.0 to 1.30.0 ([a4be72d](https://github.com/octofhir/fhirpath-rs/commit/a4be72d7bf9e3f6842b5d3feefde2fab9f63fa58))

## [0.5.18](https://github.com/octofhir/fhirpath-rs/compare/v0.5.17...v0.5.18) (2026-12-27)

- Use FHIRSchema 0.4.4 and test recursive backbone navigation over stdio ([8c2a2ff](https://github.com/octofhir/fhirpath-rs/commit/8c2a2ff51d1393144d401d6b82a9c6dfc38400ba))
- Keep qualified FHIR types across completion, hover and definition lookups ([eb5b836](https://github.com/octofhir/fhirpath-rs/commit/eb5b836b69a0a0e9baa01386670c2bc7734b6243))
- Reuse the prepared resource for FHIRPath root binding identity checks ([13afd22](https://github.com/octofhir/fhirpath-rs/commit/13afd22c58e42d6afb955b10e4c8793dd23170da))

## [0.5.17](https://github.com/octofhir/fhirpath-rs/compare/v0.5.16...v0.5.17) (2026-12-27)

- Reuse writable FHIRPath scopes across invariants while isolating retained contexts ([4b69f31](https://github.com/octofhir/fhirpath-rs/commit/4b69f31beecb55d21013d7666e6cb255f62df161))
- Use FHIRSchema 0.4.3 in the CLI and UCUM 0.9.5 in FHIRPath ([5b27cbb](https://github.com/octofhir/fhirpath-rs/commit/5b27cbb4c4990a435f4be57b588283ec5dfa14d2))
- Share singleton roots and unchanged host bindings across prepared constraints ([08a4efc](https://github.com/octofhir/fhirpath-rs/commit/08a4efc97b783e283bc0beeb399c0b27127741b3))
- Flatten deferred FHIRPath projections directly into selection results ([6f182d6](https://github.com/octofhir/fhirpath-rs/commit/6f182d6db3e7efdb2d2104a7c35dff2656f6375e))
- Share singleton payloads for first, last and positional selection ([e7580c9](https://github.com/octofhir/fhirpath-rs/commit/e7580c92c8f2ef4a6d588cf908811e1822e685b6))
- Share validation focus across isolated constraint scopes and document session reuse ([bb431d4](https://github.com/octofhir/fhirpath-rs/commit/bb431d437e042ab094b6fd5f22584d57cd54b1b8))
- Build typed validation session inputs directly from immutable nodes ([6c188d7](https://github.com/octofhir/fhirpath-rs/commit/6c188d75bef430c28c650af26e91a84f9af3bf34))
- Make the FHIRPath quick start runnable and show typed date evaluation ([d06ca7a](https://github.com/octofhir/fhirpath-rs/commit/d06ca7a73e01db010a1751d1f4aee3cc32abbaab))
- Reuse FHIR input type metadata and borrow prepared scalars during validation ([88b06ec](https://github.com/octofhir/fhirpath-rs/commit/88b06ec93b03b46b4dd8e03a38d5acd9a5e04a11))
- Reuse evaluation contexts and primitive metadata, enforce singleton contains operands ([20592b2](https://github.com/octofhir/fhirpath-rs/commit/20592b2ea79597e6d76eb3ff4c3240928c429d77))

## [0.5.16](https://github.com/octofhir/fhirpath-rs/compare/v0.5.15...v0.5.16) (2026-12-26)

- fix: preserve pathname in metadata-aware evaluation and CLI output [skip pages] ([ae1b32d](https://github.com/octofhir/fhirpath-rs/commit/ae1b32da100b6a844ee9e8dae4a5f10f45a77b6e))

## [0.5.15](https://github.com/octofhir/fhirpath-rs/compare/v0.5.14...v0.5.15) (2026-12-26)

- Use FHIRSchema 0.4.2 in the CLI and conformance tools [skip pages] ([17abac7](https://github.com/octofhir/fhirpath-rs/commit/17abac786e006c305b43f1465858c0ab80ac441e))
- Enable pathname tracking before executing lowered property chains [skip pages] ([d3863d0](https://github.com/octofhir/fhirpath-rs/commit/d3863d0f8916f1e436fc71a805bc1c95209c80c6))
- Share projected strings until FHIRPath callers need owned values [skip pages] ([915c32d](https://github.com/octofhir/fhirpath-rs/commit/915c32d9031c14ccbe18c7cf4e58c9b635bbeffc))
- Reuse sibling model lookups and avoid VM scheduling and unrelated extension decoding [skip pages] ([1300e96](https://github.com/octofhir/fhirpath-rs/commit/1300e962fb98f5628bcb67542d44f9095d123723))
- Defer primitive extension materialization and filter shared nodes by URL [skip pages] ([09a43ec](https://github.com/octofhir/fhirpath-rs/commit/09a43ecf9d66c96a2add3e885521d51b9afc96fb))
- Project typed strings directly and reuse primitive tags with metadata [skip pages] ([153dcb3](https://github.com/octofhir/fhirpath-rs/commit/153dcb3460a9560b3faa33bb568b2a874f534df3))
- Reuse string focus buffers and build primitive extension nodes directly [skip pages] ([4138174](https://github.com/octofhir/fhirpath-rs/commit/41381742b6842017292e06e0f8e8fb7dd77a2d3a))
- Reuse prepared model lookups and project shared FHIR nodes directly [skip pages] ([7cf62f4](https://github.com/octofhir/fhirpath-rs/commit/7cf62f45526c0aa5da458e1adbc4543936ddd83a))
- Reuse plain boolean results and primitive fallback types in FHIRPath navigation ([a83e68a](https://github.com/octofhir/fhirpath-rs/commit/a83e68a723d029b5879afaf4a6096060ce43f582))
- Reuse isolated lambda scopes and avoid temporary scalar types during navigation ([a8eb7bc](https://github.com/octofhir/fhirpath-rs/commit/a8eb7bcf7499d982289e77b828ccf5ed7899fcb1))
- build(deps): bump the docs-dependencies group across 1 directory with 4 updates ([948aea0](https://github.com/octofhir/fhirpath-rs/commit/948aea05bea6f78c3edf0d706b7597b73f7146a9))
- deps(deps): bump indexmap from 2.14.2 to 2.15.0 ([829b948](https://github.com/octofhir/fhirpath-rs/commit/829b948ea5a2f169a18603cd5163793c09c379b8))
- Show a local FHIRPath query with the Homebrew CLI and clarify R6 coverage [skip pages] ([8be7aae](https://github.com/octofhir/fhirpath-rs/commit/8be7aae584da9c622a4e19087844e2de041faf23))
- chore: use FHIRSchema 0.4.0 in tooling and trim library dependencies ([8cd915d](https://github.com/octofhir/fhirpath-rs/commit/8cd915df74864c985ad587565c75410ea8279702))

## [0.5.14](https://github.com/octofhir/fhirpath-rs/compare/v0.5.13...v0.5.14) (2026-12-15)

- chore: replace yanked lockfile entries and simplify REPL checks ([39e18d7](https://github.com/octofhir/fhirpath-rs/commit/39e18d73e7645c9e06016daec524d1d57cdb73c5))
- perf: borrow string search and substring arguments during synchronous evaluation ([1016e58](https://github.com/octofhir/fhirpath-rs/commit/1016e58e9cc4392c3754141f2080e92d77a70f7e))
- fix: use the selected release version in the changelog and pin release sources ([d871cbe](https://github.com/octofhir/fhirpath-rs/commit/d871cbec923a99c4b073fccf2edfd5ea52bbed86))
- fix: require singleton strings for indexOf and lastIndexOf ([64dca5c](https://github.com/octofhir/fhirpath-rs/commit/64dca5cffc5d8381229d6c1654fbf40cd723effb))
- fix: count Unicode scalars in a singleton string with length() ([a985348](https://github.com/octofhir/fhirpath-rs/commit/a9853489eca6012f0335c10987d9ff7af1be5fb2))
- test: expand AdministrativeGender from published R5 fixtures in both runners ([b1f80cf](https://github.com/octofhir/fhirpath-rs/commit/b1f80cf81e78aee82ac79b5d2bf5d8148d3ce5c7))
- fix: require a singleton receiver for FHIRPath string transformations ([000c747](https://github.com/octofhir/fhirpath-rs/commit/000c747bec9903955dc8e709f808f7f9707a37d7))
- feat: opt into ordered FHIRPath equivalence per context and CLI evaluation ([94e0164](https://github.com/octofhir/fhirpath-rs/commit/94e01646f361850af6dd519f1a7efe2410b7b48a))
- Refresh the FHIRPath 3.1 ballot snapshot and verify pinned sources offline in CI ([9b7d50a](https://github.com/octofhir/fhirpath-rs/commit/9b7d50aa76fc363fd040a53c49b467e745962392))
- fix: align complete UCUM units before FHIRPath multiplication and division ([3129300](https://github.com/octofhir/fhirpath-rs/commit/31293003215ee55dbe36c6cb73678699db134f02))
- feat: construct ordered collections with list and accept combine preserveOrder ([193469f](https://github.com/octofhir/fhirpath-rs/commit/193469fb1d75b6d8fcecc16a8436b5e5ba65f43d))
- Require singleton strings on both sides of FHIRPath string predicates ([74821be](https://github.com/octofhir/fhirpath-rs/commit/74821be4347bd0fcf342d89c315c62af2fcf2eb0))
- Align repeating primitive values with their FHIR JSON extensions ([e0ce1a3](https://github.com/octofhir/fhirpath-rs/commit/e0ce1a3cf4456a114c51217ce0a991009e76031e))
- Return a single System primitive from FHIR getValue() ([fcccb98](https://github.com/octofhir/fhirpath-rs/commit/fcccb9877ea6ecfe4483cdcb0eee8b3cf5244264))
- Require singleton quantities after numeric conversion in comparable() ([18372eb](https://github.com/octofhir/fhirpath-rs/commit/18372eb6ae0ecbc759aaebe0ee88cf3d081485a3))
- Compare known calendar fields before treating Date and DateTime equality as uncertain ([b2ea054](https://github.com/octofhir/fhirpath-rs/commit/b2ea054bd162b6e13614adf4e7a072b91ef82a6d))
- Preserve date precision when ordering Date and DateTime operands ([5d9711f](https://github.com/octofhir/fhirpath-rs/commit/5d9711f2c0e21163f6a5aba6c27e98bf5cab2f4f))
- Resolve relative and versioned references to a standalone host from contained resources ([7575d86](https://github.com/octofhir/fhirpath-rs/commit/7575d86aceda2a40ad74cd0d86f7a773afaea1c5))
- Resolve named fragments against the host root in prepared invariants ([2077970](https://github.com/octofhir/fhirpath-rs/commit/2077970bfe30dd3cf55a2d6c0c819a19cf6a68f8))

# [0.5.13](https://github.com/octofhir/fhirpath-rs/compare/v0.5.12...v0.5.13) (2026-12-15)


### Bug Fixes

* compute exact numeric boundaries without overflow or precision truncation ([815fee9](https://github.com/octofhir/fhirpath-rs/commit/815fee9619b833405487cf1be3400f1fbadf2920))
* enforce parser depth for nested expressions and operator chains ([57e7de6](https://github.com/octofhir/fhirpath-rs/commit/57e7de6eccaca7da4f336b62e51f23d9731df98a))
* parse FHIRPath quantity strings with optional unit spacing ([f2953fb](https://github.com/octofhir/fhirpath-rs/commit/f2953fbcbc322174745f7b8d690eb81181c315ae))
* retain boundary operand types in arithmetic analysis ([8d2c913](https://github.com/octofhir/fhirpath-rs/commit/8d2c913482210ada16fc622eba4d136d841b62c3))


### Features

* bound intermediate FHIRPath strings per evaluation context ([a95d307](https://github.com/octofhir/fhirpath-rs/commit/a95d3079c242b01599538339c29c8ba86c4a023c))



## [0.5.12](https://github.com/octofhir/fhirpath-rs/compare/v0.5.11...v0.5.12) (2026-12-10)


### Bug Fixes

* **ci:** restrict workflow token permissions ([2ac1f7b](https://github.com/octofhir/fhirpath-rs/commit/2ac1f7bbe4111bf34b05fbea54333910fae9dcd3))
* correct FHIRPath evaluation edge cases ([02ac728](https://github.com/octofhir/fhirpath-rs/commit/02ac72865dbae0214f6d602baf95efb16bd78ab7)), closes [#204](https://github.com/octofhir/fhirpath-rs/issues/204)
* **deps:** update Cargo dependencies and patch url ([ecf2a2d](https://github.com/octofhir/fhirpath-rs/commit/ecf2a2dcf53312564dd9d335501446d4baa0e02f))
* **docs:** upgrade Astro and remediate npm advisories ([f8cdf1f](https://github.com/octofhir/fhirpath-rs/commit/f8cdf1ff1ec7ce1cc96b35c2e5096ac13ed16eb0))



## [0.5.11](https://github.com/octofhir/fhirpath-rs/compare/v0.5.10...v0.5.11) (2026-11-20)


### Bug Fixes

* an absent element is not a sibling whose name starts the same way ([cb360fd](https://github.com/octofhir/fhirpath-rs/commit/cb360fd34c716bfb1a6b75b23525b03185416855)), closes [#195](https://github.com/octofhir/fhirpath-rs/issues/195)


### Performance Improvements

* speed up prepared FHIRPath evaluation ([1778a07](https://github.com/octofhir/fhirpath-rs/commit/1778a07a702ec596b3398a855c8d1d407a3f2a98))



## [0.5.9](https://github.com/octofhir/fhirpath-rs/compare/v0.5.8...v0.5.9) (2026-11-06)


### Features

* debug trace of an evaluation ([bbb45de](https://github.com/octofhir/fhirpath-rs/commit/bbb45de60bd81e2b138f62e72a927591709709fb))



## [0.5.8](https://github.com/octofhir/fhirpath-rs/compare/v0.5.7...v0.5.8) (2026-11-06)


### Bug Fixes

* FHIRPath 3.0 singleton evaluation, unary operators and Time precision ([fce03e6](https://github.com/octofhir/fhirpath-rs/commit/fce03e6b69f07b87b62c7a30687005bfb65a9fac))



## [0.5.7](https://github.com/octofhir/fhirpath-rs/compare/v0.5.6...v0.5.7) (2026-11-05)


### Bug Fixes

* a primitive with only extensions is an element that exists ([82d08d7](https://github.com/octofhir/fhirpath-rs/commit/82d08d7a652f78275250b52b4f301635c8036ec6))



## [0.5.6](https://github.com/octofhir/fhirpath-rs/compare/v0.5.5...v0.5.6) (2026-11-04)


### Features

* hasTemplateIdOf() resolves template profiles ([17baa4f](https://github.com/octofhir/fhirpath-rs/commit/17baa4f3442d858517195912c32ee1221c52509b))



## [0.5.5](https://github.com/octofhir/fhirpath-rs/compare/v0.5.4...v0.5.5) (2026-11-04)


### Performance Improvements

* slim FHIRPath and stdio LSP for 0.5.5 ([6b65756](https://github.com/octofhir/fhirpath-rs/commit/6b6575685b34e04d18651bf034bde263c08c92ae))



## [0.5.4](https://github.com/octofhir/fhirpath-rs/compare/v0.5.3...v0.5.4) (2026-11-03)


### Bug Fixes

* %resource at element-level invariants is the containing resource ([e68815e](https://github.com/octofhir/fhirpath-rs/commit/e68815e6e2f0b8c0aaec517bc81a959cf691540b))



## [0.5.3](https://github.com/octofhir/fhirpath-rs/compare/v0.5.2...v0.5.3) (2026-11-03)


### Bug Fixes

* empty argument to startsWith, endsWith and contains gives an empty result ([cae7f24](https://github.com/octofhir/fhirpath-rs/commit/cae7f2418af87d6dd2a8c6b7bc248ac6db6ce0fc))



## [0.5.2](https://github.com/octofhir/fhirpath-rs/compare/v0.5.1...v0.5.2) (2026-11-03)


### Bug Fixes

* **analyzer:** check focus type guards in static analysis ([1595d5c](https://github.com/octofhir/fhirpath-rs/commit/1595d5c12525c9e202a30f38ee6e98c498134ab9))
* **parser:** align analysis membership precedence ([#193](https://github.com/octofhir/fhirpath-rs/issues/193)) ([43abf69](https://github.com/octofhir/fhirpath-rs/commit/43abf690abb96c8f56c56964553a7566f906ec01))


### Features

* add document extensions and lossless JSON evaluation ([#193](https://github.com/octofhir/fhirpath-rs/issues/193)) ([af6cb84](https://github.com/octofhir/fhirpath-rs/commit/af6cb843853e8d8ed7c65fb3df5715f8dec2fdfb))



## [0.5.1](https://github.com/octofhir/fhirpath-rs/compare/v0.4.57...v0.5.1) (2026-11-01)


### Bug Fixes

* **deps:** octofhir-ucum 0.8, quick-xml 0.42, reedline 0.52; patch webpki advisories ([9635ac3](https://github.com/octofhir/fhirpath-rs/commit/9635ac3f8d6193c0e5ab92d0b4883f55e43421c6))
* **evaluator:** a Quantity's code and system elements ([06081d5](https://github.com/octofhir/fhirpath-rs/commit/06081d51c91bafcbe85bda3c46e9c66f892f97fb))
* **evaluator:** read JSON decimals from their text, not through f64 ([014e556](https://github.com/octofhir/fhirpath-rs/commit/014e5564ba40542bc34f8cce873ee87b2f3233cc))
* **factory:** every %factory.Quantity argument is optional ([020348e](https://github.com/octofhir/fhirpath-rs/commit/020348eef467c3b18b81d63c355577fc2adaac9a))
* FHIRPath 3.1 conformance gaps found in the specification examples ([8bca644](https://github.com/octofhir/fhirpath-rs/commit/8bca644f52762c16a4d888a66a9d699869635469))
* navigate the value element of FHIR primitives ([c9db1a7](https://github.com/octofhir/fhirpath-rs/commit/c9db1a7109c79115ac1a6f196b1ec47493781e65))
* **operations:** a Date equals a DateTime of the same precision ([7d29b0a](https://github.com/octofhir/fhirpath-rs/commit/7d29b0a781e5ce979e726a4ddfbaa9490aba8413))
* **parser:** make implies left-associative ([1777e28](https://github.com/octofhir/fhirpath-rs/commit/1777e280b821d6f93768a2da8f03d3b5fa2f920c))
* **parser:** put xor at the same precedence as or ([691ac0e](https://github.com/octofhir/fhirpath-rs/commit/691ac0e4df56898c0a2e1d271602fbe6b5416409)), closes [#12](https://github.com/octofhir/fhirpath-rs/issues/12)
* **terminology:** memberOf asks the provider about the value set, not the code ([700de02](https://github.com/octofhir/fhirpath-rs/commit/700de029eb50854790c4bcde7ffbb24c2cf7adec))


### Features

* **cli:** --server-url for %server, sql-on-fhir functions enabled ([5c27c63](https://github.com/octofhir/fhirpath-rs/commit/5c27c63be5b776b75d1c6d8044a781cc5dbff6a0))
* compile-time type guards, as() on FHIR primitives, supported versions ([28a094d](https://github.com/octofhir/fhirpath-rs/commit/28a094dd518e8e2e6ca0b759d60eb630b2543446))
* FHIRPath 3.x features and spec conformance fixes ([e8b891b](https://github.com/octofhir/fhirpath-rs/commit/e8b891ba25b06dbe6f377c50e17955ff765b9072))



## [0.4.57](https://github.com/octofhir/fhirpath-rs/compare/v0.4.56...v0.4.57) (2026-10-19)


### Bug Fixes

* **deps:** update canonical manager and patch TLS vulnerabilities ([992cdd5](https://github.com/octofhir/fhirpath-rs/commit/992cdd5e683cb4c5bc421e215088f358ffcaced3))
* **evaluator:** a date-only dateTime value is still a dateTime ([c3cc571](https://github.com/octofhir/fhirpath-rs/commit/c3cc571347be735e3c515edcc314dda82e2bb2c4))
* **functions:** a datetime boundary states the offset it pins ([8f63174](https://github.com/octofhir/fhirpath-rs/commit/8f63174667984ebfbd1fe5f93790dab3d6300da5))
* **functions:** hasValue() is true only for a single primitive with a value ([0f1df14](https://github.com/octofhir/fhirpath-rs/commit/0f1df14c94031875bcff0b8009af228c51a43cb7))
* **functions:** widen date/time boundaries to full precision by default ([4f766db](https://github.com/octofhir/fhirpath-rs/commit/4f766db92cca4d83c0d62770757e0b25e87466fa))
* **parser:** give is/as the precedence the FHIRPath spec defines ([cb8ef73](https://github.com/octofhir/fhirpath-rs/commit/cb8ef7365ae2c1362a92de791f4fcd65c1484a4f)), closes [#06](https://github.com/octofhir/fhirpath-rs/issues/06) [#07](https://github.com/octofhir/fhirpath-rs/issues/07) [#08](https://github.com/octofhir/fhirpath-rs/issues/08)
* **test:** move parser timing checks out of coverage tests ([f86fefe](https://github.com/octofhir/fhirpath-rs/commit/f86fefef8fa599f081768e50354ad6049d0bbea3))



## [0.4.55](https://github.com/octofhir/fhirpath-rs/compare/v0.4.54...v0.4.55) (2026-09-09)


### Performance Improvements

* **evaluator:** streamline FHIRPath execution ([d82a67c](https://github.com/octofhir/fhirpath-rs/commit/d82a67c495c52793e3439896d4102fd8ce7af498))
* finalize prepared FHIRPath execution ([0d49b19](https://github.com/octofhir/fhirpath-rs/commit/0d49b1984b9ca1151396757bdb9e3545d6fd4205))



## [0.4.53](https://github.com/octofhir/fhirpath-rs/compare/v0.4.51...v0.4.53) (2026-07-24)


### Performance Improvements

* **evaluator:** share element-type resolution cache across evaluations ([3ae159b](https://github.com/octofhir/fhirpath-rs/commit/3ae159b5162aed528ceca31900ae3f0766a76318))
* hoist loop invariants in the remaining lambda functions ([48df8b8](https://github.com/octofhir/fhirpath-rs/commit/48df8b8fcd47a2c0b0a7df1c370849814feb3129))
* make dom-3 linear via lambda hoisting and traversal caches ([e903a24](https://github.com/octofhir/fhirpath-rs/commit/e903a2423402bc7efdfa275dd5412e2981a498b1))



## [0.4.51](https://github.com/octofhir/fhirpath-rs/compare/v0.4.50...v0.4.51) (2026-07-14)


### Bug Fixes

* short-circuit logical operators, model typed constraint contexts ([7bf061e](https://github.com/octofhir/fhirpath-rs/commit/7bf061ee441c2148b773a903c31492d0a8372703))



## [0.4.50](https://github.com/octofhir/fhirpath-rs/compare/v0.4.49...v0.4.50) (2026-07-04)


### Features

* shared-context constraints, lambda env-var scoping, typed tree nav ([aad274c](https://github.com/octofhir/fhirpath-rs/commit/aad274c8140acdc3c61487be7ac2c625ad007653))



## [0.4.49](https://github.com/octofhir/fhirpath-rs/compare/v0.4.48...v0.4.49) (2026-07-03)


### Bug Fixes

* restore analyzer choice diagnostics ([2762489](https://github.com/octofhir/fhirpath-rs/commit/2762489f33cc643ddb0cc17e8b20a0c519820a93))



## [0.4.48](https://github.com/octofhir/fhirpath-rs/compare/v0.4.47...v0.4.48) (2026-06-28)


### Bug Fixes

* **eval,lsp:** ofType/is/as on polymorphic resources + correct diagnostics ([1353860](https://github.com/octofhir/fhirpath-rs/commit/13538602dd9118394bdf827d7f378f3fef458157))



## [0.4.47](https://github.com/octofhir/fhirpath-rs/compare/v0.4.46...v0.4.47) (2026-06-20)


### Bug Fixes

* clippy issues ([fb948e6](https://github.com/octofhir/fhirpath-rs/commit/fb948e6483c7557a1c4d70de8a69e3f45b2bfe01))



## [0.4.46](https://github.com/octofhir/fhirpath-rs/compare/v0.4.45...v0.4.46) (2026-05-16)



## [0.4.45](https://github.com/octofhir/fhirpath-rs/compare/v0.4.44...v0.4.45) (2026-04-27)



## [0.4.44](https://github.com/octofhir/fhirpath-rs/compare/v0.4.43...v0.4.44) (2026-03-06)


### Features

* lsp improvements ([cc46369](https://github.com/octofhir/fhirpath-rs/commit/cc46369bed815ddcadac9828ce271736b9759120))



## [0.4.43](https://github.com/octofhir/fhirpath-rs/compare/v0.4.42...v0.4.43) (2026-02-19)


### Bug Fixes

* use TypeInfo::clone for context item type information ([da7ae2e](https://github.com/octofhir/fhirpath-rs/commit/da7ae2ea8251729b346d1343aa2c023f2b6be0e1))



## [0.4.42](https://github.com/octofhir/fhirpath-rs/compare/v0.4.41...v0.4.42) (2026-02-15)


### Bug Fixes

* htmlChecks function behaviour ([210b1ef](https://github.com/octofhir/fhirpath-rs/commit/210b1ef19cb44f574d5fd249f159033609c40d79))



## [0.4.41](https://github.com/octofhir/fhirpath-rs/compare/v0.4.40...v0.4.41) (2026-02-15)


### Features

* %server, %factory and missed FHIR specific functions ([d4ce624](https://github.com/octofhir/fhirpath-rs/commit/d4ce624cfdafcec500448b82ed726fff24cc3a42))



## [0.4.40](https://github.com/octofhir/fhirpath-rs/compare/v0.4.39...v0.4.40) (2026-02-15)


### Bug Fixes

* quantity number serialization ([81eab35](https://github.com/octofhir/fhirpath-rs/commit/81eab3518091717bd993953f91d14407b5afa636))



## [0.4.39](https://github.com/octofhir/fhirpath-rs/compare/v0.4.38...v0.4.39) (2026-01-30)


### Features

* improve speed by reduce clone and memory allocation ([617cab1](https://github.com/octofhir/fhirpath-rs/commit/617cab1a98b56d4f533e59a2a975fd5f3014e718))



## [0.4.38](https://github.com/octofhir/fhirpath-rs/compare/v0.4.37...v0.4.38) (2026-01-21)


### Bug Fixes

* value() function ([a3fadba](https://github.com/octofhir/fhirpath-rs/commit/a3fadba48f2fb6d111bf9dd59e833d513b55a926))



## [0.4.37](https://github.com/octofhir/fhirpath-rs/compare/v0.4.36...v0.4.37) (2026-01-11)


### Performance Improvements

* improve descendants function ([2672150](https://github.com/octofhir/fhirpath-rs/commit/26721508b782015d90541b6d8923856fef203fba))



## [0.4.36](https://github.com/octofhir/fhirpath-rs/compare/v0.4.35...v0.4.36) (2026-01-10)


### Bug Fixes

* calendar unit comparasion ([debb5b5](https://github.com/octofhir/fhirpath-rs/commit/debb5b546383257b36d2a2029564ae7f633c8b8c))



## [0.4.35](https://github.com/octofhir/fhirpath-rs/compare/v0.4.34...v0.4.35) (2026-01-07)


### Bug Fixes

* operator precedence handling ([79361b9](https://github.com/octofhir/fhirpath-rs/commit/79361b96651218baf3942498180cab5a4080005f))
* ratatui fixes and clippy warnings ([ca2ac6d](https://github.com/octofhir/fhirpath-rs/commit/ca2ac6dafdb130c4f72474ddfadb42463b91a426))



## [0.4.34](https://github.com/octofhir/fhirpath-rs/compare/v0.4.33...v0.4.34) (2025-12-30)


### Features

* performance improved ([b05f368](https://github.com/octofhir/fhirpath-rs/commit/b05f368bb9bf031c73041821096cdea85f9034c4))



## [0.4.33](https://github.com/octofhir/fhirpath-rs/compare/v0.4.32...v0.4.33) (2025-12-24)


### Features

* support rootResource variable by default ([64186a7](https://github.com/octofhir/fhirpath-rs/commit/64186a72f44bf992331c2d3a0de9565a6044275a))



## [0.4.32](https://github.com/octofhir/fhirpath-rs/compare/v0.4.31...v0.4.32) (2025-12-18)


### Bug Fixes

* extension extracting ([24664b3](https://github.com/octofhir/fhirpath-rs/commit/24664b33d5853e9149ee483bd4233b57c86375d9))
* failed analyzer tests ([ebfdf01](https://github.com/octofhir/fhirpath-rs/commit/ebfdf01491f2f87b9040d567923cac3bef19b2c4))



## [0.4.31](https://github.com/octofhir/fhirpath-rs/compare/v0.4.30...v0.4.31) (2025-12-04)


### Features

* support LONG numbers from latest grammar changes ([6b9c91f](https://github.com/octofhir/fhirpath-rs/commit/6b9c91fa0c9f9359c3223429a7119952b0b30a54))



## [0.4.30](https://github.com/octofhir/fhirpath-rs/compare/v0.4.29...v0.4.30) (2025-11-24)



## [0.4.29](https://github.com/octofhir/fhirpath-rs/compare/v0.4.28...v0.4.29) (2025-11-18)


### Features

* support new changes from current specification ([e3f7f45](https://github.com/octofhir/fhirpath-rs/commit/e3f7f4505b30706af7c95d96a1d766c18ec35a42))
* support new math function form latest spec updates ([4bb29de](https://github.com/octofhir/fhirpath-rs/commit/4bb29de3142732b4529be64bde93c6cd1e2a8177))



## [0.4.28](https://github.com/octofhir/fhirpath-rs/compare/v0.4.27...v0.4.28) (2025-11-07)


### Bug Fixes

* fmt ([73b2a77](https://github.com/octofhir/fhirpath-rs/commit/73b2a77360ebbb658f9c0f9c74da6cd5f1970321))
* fmt and check errros ([2a897f2](https://github.com/octofhir/fhirpath-rs/commit/2a897f294eebae0123686eb827507e38b7df7fff))
* notifier error ([be7dd20](https://github.com/octofhir/fhirpath-rs/commit/be7dd2016ed037f2ef9ac6f9e3dfbe63d9130503))
* warnings and clippy errors ([26c046a](https://github.com/octofhir/fhirpath-rs/commit/26c046a6f8c4d18e5c6973bbb06f52f817293192))


### Features

* improve cli  crate ([bc51d61](https://github.com/octofhir/fhirpath-rs/commit/bc51d61b3fe846eaaae83bbc691277a78f5375f9))



## [0.4.27](https://github.com/octofhir/fhirpath-rs/compare/v0.4.26...v0.4.27) (2025-09-26)


### Features

* improve server capabilities ([a1c4d11](https://github.com/octofhir/fhirpath-rs/commit/a1c4d1117930cfee6715c3150fe166a19147100b))



## [0.4.26](https://github.com/octofhir/fhirpath-rs/compare/v0.4.25...v0.4.26) (2025-09-25)


### Bug Fixes

* fmt ([dad0520](https://github.com/octofhir/fhirpath-rs/commit/dad0520d147ada712a0c4090064ac5009354b53f))


### Features

* improve benchmarking and add profiling capabilities with `pprof` ([15e3b9b](https://github.com/octofhir/fhirpath-rs/commit/15e3b9bfb90d36722269fc6be94e9f1ab428743c))
* improve server api response ([ba0775a](https://github.com/octofhir/fhirpath-rs/commit/ba0775a4caf41b209dfd47f897086a8b916a1433))
* improve server api response ([11a99aa](https://github.com/octofhir/fhirpath-rs/commit/11a99aad0899dec1004d24da18511e3f44800031))
* introduce Terminal UI (TUI) mode with advanced features ([28dae88](https://github.com/octofhir/fhirpath-rs/commit/28dae88545b17d2e2ca242869c1edbf380cf9467))
* update quantity structure ([71aa07a](https://github.com/octofhir/fhirpath-rs/commit/71aa07aa07704418850e88c16ffae4c73273a72a))



## [0.4.25](https://github.com/octofhir/fhirpath-rs/compare/v0.4.24...v0.4.25) (2025-09-23)


### Bug Fixes

* improve code formatting and readability ([2f52757](https://github.com/octofhir/fhirpath-rs/commit/2f52757f64243f8578976022956820796c10bf24))


### Features

* enhance terminology functions with stricter validation and improved behavior ([8e349c0](https://github.com/octofhir/fhirpath-rs/commit/8e349c054b28d74e331641bb2acc2fdf269c4923))
* enhance variable handling in FHIRPath evaluator ([df0bb30](https://github.com/octofhir/fhirpath-rs/commit/df0bb30a670b43b2bb15010b7b74564cb15940be))
* improve type handling and quantity conversions in FHIRPath evaluator ([9ee6c7f](https://github.com/octofhir/fhirpath-rs/commit/9ee6c7fd043ef4c5365b0bbe2f366f641ec98a18))



## [0.4.24](https://github.com/octofhir/fhirpath-rs/compare/v0.4.23...v0.4.24) (2025-09-21)


### Bug Fixes

* formatting ([5384ebd](https://github.com/octofhir/fhirpath-rs/commit/5384ebded4f37ece452b429ce23f0f7bd8939940))
* remove unsued assets ([45e6f45](https://github.com/octofhir/fhirpath-rs/commit/45e6f458ac338c2d825d054fa926a1377bc89e00))


### Features

* enable server subcommand ([ebe1f61](https://github.com/octofhir/fhirpath-rs/commit/ebe1f6147f95e192668af54126806363c86a46a2))
* repl subcommand ([45392c0](https://github.com/octofhir/fhirpath-rs/commit/45392c066e991008e9709635447ecef0540746cf))



## [0.4.23](https://github.com/octofhir/fhirpath-rs/compare/v0.4.21...v0.4.23) (2025-09-21)


### Bug Fixes

* fmt and clippy warnings ([c9895b3](https://github.com/octofhir/fhirpath-rs/commit/c9895b3df7a424ce23d2c743526dc3ae6fb8b00f))


### Features

* cli repl and pretty errors ([61dac0a](https://github.com/octofhir/fhirpath-rs/commit/61dac0aad7a7acc0d2dc36ce9ccdc78c08c92761))
* server ([1791507](https://github.com/octofhir/fhirpath-rs/commit/179150764be69fb3f91f88f0b8252d4273ac78c6))



## [0.4.21](https://github.com/octofhir/fhirpath-rs/compare/v0.4.18...v0.4.21) (2025-08-29)


### Bug Fixes

* build script ([9ca0387](https://github.com/octofhir/fhirpath-rs/commit/9ca038746956f1aab9b5160c63af996172a79b08))
* failed tests ([0730113](https://github.com/octofhir/fhirpath-rs/commit/07301136272f1ade306e2e9d4c0f4ac5f4dadfa9))
* remove duplicated build ([d9803e5](https://github.com/octofhir/fhirpath-rs/commit/d9803e56cf1f02586b750bf9125a7d1c57ae3cf2))
* slippy errors ([e39ad8a](https://github.com/octofhir/fhirpath-rs/commit/e39ad8af13dfa695b0540bce66ab2982f8abb7a8))


### Features

* introduce repl and simple web server ([f138586](https://github.com/octofhir/fhirpath-rs/commit/f1385866bb90f175c667456a8124248b426a2c0a))
* user serde and introduce repl subcommand for cli ([03e33a2](https://github.com/octofhir/fhirpath-rs/commit/03e33a29e6e08af46bf2f62f5dac3b81121a47b1))



## [0.4.18](https://github.com/octofhir/fhirpath-rs/compare/v0.4.17...v0.4.18) (2025-08-27)


### Bug Fixes

* doc tests ([61a6d6a](https://github.com/octofhir/fhirpath-rs/commit/61a6d6a55ac6127d30a43c5c226a3384711cb8e9))
* formatting ([9c8c974](https://github.com/octofhir/fhirpath-rs/commit/9c8c974fd650aba3bba80d711350cfdbd875f6df))
* formatting ([d24c56a](https://github.com/octofhir/fhirpath-rs/commit/d24c56abcfcb7193d2e15a360d6db6352ebfe900))


### Features

* improve analyzer features ([595dd64](https://github.com/octofhir/fhirpath-rs/commit/595dd641cdc0f4f1b1c2e98b636e4ff02a5ec41c))



## [0.4.17](https://github.com/octofhir/fhirpath-rs/compare/v0.4.16...v0.4.17) (2025-08-26)


### Bug Fixes

* improve FHIRPath function implementations and test coverage ([3fb4046](https://github.com/octofhir/fhirpath-rs/commit/3fb40465fe868456353bb0852d1295147f3227de))


### Features

* improve test coverage ([7dc53d3](https://github.com/octofhir/fhirpath-rs/commit/7dc53d35877c9e525cec715d366e4bf5daa58004))
* porgress with test compliance ([18f4c38](https://github.com/octofhir/fhirpath-rs/commit/18f4c387b8bf80ca25fcd1878fe956afa2758762))
* simplify registry and make it more maintanable ([0a2e9db](https://github.com/octofhir/fhirpath-rs/commit/0a2e9db2e3627ecde1e8026eab9b5754b0f2bd2a))



## [0.4.16](https://github.com/octofhir/fhirpath-rs/compare/v0.4.15...v0.4.16) (2025-08-22)


### Bug Fixes

* clippy errors ([19b7cdb](https://github.com/octofhir/fhirpath-rs/commit/19b7cdb1a83dc236f5d21410418e03fe76fe9d07))
* remove wrong usage ([f845bf0](https://github.com/octofhir/fhirpath-rs/commit/f845bf06d562d20d277afdba2f59d24af792d01b))
* some code quality issues ([4dd6a7a](https://github.com/octofhir/fhirpath-rs/commit/4dd6a7a49f9064c7da59775e65501951754ad839))


### Features

* improve model provider for advanced type operations ([dae1bbe](https://github.com/octofhir/fhirpath-rs/commit/dae1bbeb613e2c3a1e7071fe953d9dd0f90f8f33))



## [0.4.15](https://github.com/octofhir/fhirpath-rs/compare/v0.4.13...v0.4.15) (2025-08-20)


### Bug Fixes

* formatting ([ba897d4](https://github.com/octofhir/fhirpath-rs/commit/ba897d401cb76111d1705a38b3e8c249b656922e))
* metadata for package ([37f4e34](https://github.com/octofhir/fhirpath-rs/commit/37f4e34842c673eef3a9b7d49ce75529073e41c2))


### Features

* introduce analayzer create ([d7f50fe](https://github.com/octofhir/fhirpath-rs/commit/d7f50fe46fcdeb68c47a525e2c4d95cc97ecd5b2))



## [0.4.13](https://github.com/octofhir/fhirpath-rs/compare/v0.4.12...v0.4.13) (2025-08-19)


### Features

* add new function from current continius build and fix some test cases ([6deab47](https://github.com/octofhir/fhirpath-rs/commit/6deab4727ad8c01f13b311003fbf1ccdf76f5111))



## [0.4.12](https://github.com/octofhir/fhirpath-rs/compare/v0.4.11...v0.4.12) (2025-08-19)


### Performance Improvements

* improve tokenizer performance ([e405b13](https://github.com/octofhir/fhirpath-rs/commit/e405b13e2fb226d641a81594ff97d1ef2ca397ba))



## [0.4.11](https://github.com/octofhir/fhirpath-rs/compare/v0.4.10...v0.4.11) (2025-08-18)


### Performance Improvements

* start improving tokenizer performance ([644bff1](https://github.com/octofhir/fhirpath-rs/commit/644bff11a2422af0dc4ac38f52358f34c1a0f179))



## [0.4.10](https://github.com/octofhir/fhirpath-rs/compare/8e67967698de310fbdf3b2de36c3a9a999e8c13c...v0.4.10) (2025-08-18)


### Bug Fixes

* all build errors ([c5f8fac](https://github.com/octofhir/fhirpath-rs/commit/c5f8fac5829d6c46eae021b337e977c020e6561c))
* all checks error ([49fdc38](https://github.com/octofhir/fhirpath-rs/commit/49fdc389ba64034ba7458860ed766bda718af33e))
* check issues ([ed29e6b](https://github.com/octofhir/fhirpath-rs/commit/ed29e6bbb555f8da56618ad1df57cbb149ddeaf4))
* code warning ([937577a](https://github.com/octofhir/fhirpath-rs/commit/937577aded4d6049a5e2853e63eb57a469f1e4e6))
* correct resolve function implementation ([6473e45](https://github.com/octofhir/fhirpath-rs/commit/6473e45cbc9f94d09e952dce4d80e424269b9700))
* examples formatting ([af7c8fe](https://github.com/octofhir/fhirpath-rs/commit/af7c8fea1b76d65b1424e49590bd519ee6ec3a3e))
* formatting ([ee1f7ce](https://github.com/octofhir/fhirpath-rs/commit/ee1f7ce1b0a73640eb8ac216db4458b0c9308f88))
* formatting ([d33b768](https://github.com/octofhir/fhirpath-rs/commit/d33b768e2860714a22487022c13eae41a831061a))
* formatting ([15e51f2](https://github.com/octofhir/fhirpath-rs/commit/15e51f2f509e7121bf533faf26d8d694d63b3e2d))
* formatting ([37348e8](https://github.com/octofhir/fhirpath-rs/commit/37348e8a362abe454bfd2c7ffbb4eb4967eb689f))
* quality issues ([9670e80](https://github.com/octofhir/fhirpath-rs/commit/9670e8022e5d1ab1289937ff11e970eaf8ee4ad1))
* remove unsupported tags for crates.io ([e33fd78](https://github.com/octofhir/fhirpath-rs/commit/e33fd78030bed52b7f88cbd64370833c7f83f7a4))
* resolve Ubuntu OpenSSL build error in canary workflow ([e87ecd8](https://github.com/octofhir/fhirpath-rs/commit/e87ecd87fceb70ab0148267cc483a55a1bf6c7b1))
* use correct deps path ([3ea624d](https://github.com/octofhir/fhirpath-rs/commit/3ea624d7cbb1a6e020006b5e7acd23372c293c13))


### Features

* add automated changelog generation system ([8e67967](https://github.com/octofhir/fhirpath-rs/commit/8e67967698de310fbdf3b2de36c3a9a999e8c13c))
* add performance profiling tools and string interning for FHIRPath ([87296c8](https://github.com/octofhir/fhirpath-rs/commit/87296c81aabdc8ef708c48cde56a475966cc68e2))
* continue improving reset coveraga for official cases, currently 50,1% passed ([5e0eaaf](https://github.com/octofhir/fhirpath-rs/commit/5e0eaaffc8121b841174c444f9e123db495deab7))
* implement missed date functions ([9ed91fd](https://github.com/octofhir/fhirpath-rs/commit/9ed91fd65385758601f72fcdd07b94b4033fa6ab))
* increase test compliance ([2b69990](https://github.com/octofhir/fhirpath-rs/commit/2b699905ef7a8f16168d73110adc8489f32c07d2))
* mode lambda fucntion into dedicated methods instead of registry based approach ([0cb0dcb](https://github.com/octofhir/fhirpath-rs/commit/0cb0dcbe36542385d7838b19d112079d378ac9da))
* new unified registry and simplified engine ([801c228](https://github.com/octofhir/fhirpath-rs/commit/801c228f7d9911fb86c23cd7e67635ab313da4c0))
* rename library to octofhir-fhirpath and set up comprehensive CI/CD ([bd6154e](https://github.com/octofhir/fhirpath-rs/commit/bd6154ec83146355a3527cd30082b542d71dcc8f))
* support publishing all crates to cratesio ([998414b](https://github.com/octofhir/fhirpath-rs/commit/998414be7730cf17c6b3cf8dddb890e1a3fc731d))
* support raw json input for cli ([f2401b0](https://github.com/octofhir/fhirpath-rs/commit/f2401b07f98f770cb1dfc7cc4c1e2f57a9b95116))
* support variables in engine ([1df5f27](https://github.com/octofhir/fhirpath-rs/commit/1df5f2740528799767b6db5c1a7a4220b8bb75e4))



