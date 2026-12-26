# Changelog

## [0.4.0](https://github.com/youmssi/donka/compare/v0.3.0...v0.4.0) (2026-12-26)


### Features

* a document library per project ([#204](https://github.com/youmssi/donka/issues/204)) ([d3cee79](https://github.com/youmssi/donka/commit/d3cee7915ae24469f1b5915f32b1d3f2730bc35e))
* a queue for branch staff to follow up requests from Fieldkit ([#203](https://github.com/youmssi/donka/issues/203)) ([d3be577](https://github.com/youmssi/donka/commit/d3be57716101e8cc3d9cf5194b04236fe0b36dc3))
* **analysis:** run a playground draft against past decisions ([#221](https://github.com/youmssi/donka/issues/221)) ([60529a4](https://github.com/youmssi/donka/commit/60529a477fffe096ae43bff33b9470ee37c7483c))
* **api:** one language-model client for explanations and authoring ([#201](https://github.com/youmssi/donka/issues/201)) ([4c79346](https://github.com/youmssi/donka/commit/4c793469b51713e4ea37636f1eb9e77c78128a5e))
* **api:** pre-qualification call back with consent, erased after a delay ([#200](https://github.com/youmssi/donka/issues/200)) ([37d90e4](https://github.com/youmssi/donka/commit/37d90e47ab4e2c18d354c7df31f9b664be1f1580))
* **authoring:** conversation that explains and revises a decision ([#211](https://github.com/youmssi/donka/issues/211)) ([622b819](https://github.com/youmssi/donka/commit/622b8197784b92d41cbe696a50d57f789a972b33))
* **authoring:** draft decisions from documents and accept them in part ([#208](https://github.com/youmssi/donka/issues/208)) ([a5bc832](https://github.com/youmssi/donka/commit/a5bc832bf8f5224bd581fe402429aeeacc59ea96))
* **authoring:** group the rules into decisions, draft each and report coverage ([#240](https://github.com/youmssi/donka/issues/240)) ([a5ec852](https://github.com/youmssi/donka/commit/a5ec852a5f4b4745e41b8a60ec0dbfb439c42825))
* **authoring:** measure authoring accuracy on fictional policies ([#207](https://github.com/youmssi/donka/issues/207)) ([7f2298e](https://github.com/youmssi/donka/commit/7f2298e42302b19584f1b7b7609aaebaa76ee5da))
* **authoring:** read documents section by section and draft with the data agreed ([#238](https://github.com/youmssi/donka/issues/238)) ([f3e1b67](https://github.com/youmssi/donka/commit/f3e1b67c1258394800355173e0423ead2723978a))
* **authoring:** read scans, pictures and tables with Docling or a vision model ([#236](https://github.com/youmssi/donka/issues/236)) ([4814d16](https://github.com/youmssi/donka/commit/4814d16ad0e25bd24360abb84deab03c2f2365d3))
* **authoring:** stream the assistant's answer as the model writes it ([#237](https://github.com/youmssi/donka/issues/237)) ([1c5cb60](https://github.com/youmssi/donka/commit/1c5cb6086edee28569de923efad72213cb1335a6))
* **infra:** run the whole of Donka on one machine in two commands ([#197](https://github.com/youmssi/donka/issues/197)) ([f59595a](https://github.com/youmssi/donka/commit/f59595ad25001a7d5e79732c218b6cd41195a2b6))
* JSON logs, root health routes and one view of every service ([#206](https://github.com/youmssi/donka/issues/206)) ([2bb3845](https://github.com/youmssi/donka/commit/2bb38456853158741d629ee279fc0a462ab6d291))
* **model:** plug in a model and it works, whatever serves it ([#225](https://github.com/youmssi/donka/issues/225)) ([ba87b6c](https://github.com/youmssi/donka/commit/ba87b6c955623065d080d52d4c912c645b4c4600))
* **model:** trace model calls in OpenTelemetry and measure hidden instructions ([#239](https://github.com/youmssi/donka/issues/239)) ([0607042](https://github.com/youmssi/donka/commit/0607042cb84be0ec709b55a3531cf8053df5f240))
* **studio:** a playground with the form, connector answers and a proposal ([#210](https://github.com/youmssi/donka/issues/210)) ([b744310](https://github.com/youmssi/donka/commit/b7443106ab7d3acfb12a5402b7bf4f015612dc10))
* **studio:** one request line in the standard's fields, checked in CI ([#209](https://github.com/youmssi/donka/issues/209)) ([78961cd](https://github.com/youmssi/donka/commit/78961cdef643d7b97323ee6043e6317a31253b8d))
* **verification:** verify a request at the branch through the Runtime ([#229](https://github.com/youmssi/donka/issues/229)) ([bf78d54](https://github.com/youmssi/donka/commit/bf78d546137f198801ddd5f145f08b8cf822bf8e))
* **web:** edit a decision's form steps, answer labels and result wording ([#196](https://github.com/youmssi/donka/issues/196)) ([fb3e250](https://github.com/youmssi/donka/commit/fb3e250ecfb118933745a166562a3685326d9cab))
* **web:** owners manage who new requests go to ([#243](https://github.com/youmssi/donka/issues/243)) ([34b0df1](https://github.com/youmssi/donka/commit/34b0df146a71f955fa891553c8fccc8b59b777ae))
* **web:** the live journeys take the how-to guides' screens at each release ([#216](https://github.com/youmssi/donka/issues/216)) ([813b1c5](https://github.com/youmssi/donka/commit/813b1c5b47ea972cfd3aa321b96e11945c30add9))


### Bug Fixes

* **deps:** patch semver, glob, minimatch, uuid and the AI SDK utilities in the web app ([#234](https://github.com/youmssi/donka/issues/234)) ([df58230](https://github.com/youmssi/donka/commit/df58230af485240bc20b18f12660facdc2d7c6ab))
* **deps:** run rule JavaScript on a patched QuickJS; patch parse5 and probe-image-size ([#222](https://github.com/youmssi/donka/issues/222)) ([39a54e3](https://github.com/youmssi/donka/commit/39a54e339edc0f218ad89eda206c55b49fa1c8a9))
* **web:** show the kept answer once when it arrives before the stream ends ([#250](https://github.com/youmssi/donka/issues/250)) ([e4aa046](https://github.com/youmssi/donka/commit/e4aa04625dff95ce2ffe77c911888edc18351f42))
* **web:** stop the cut-off sign-in probe that fails the WebKit journeys ([#256](https://github.com/youmssi/donka/issues/256)) ([bd73d77](https://github.com/youmssi/donka/commit/bd73d77ce00d6e7f6ee2353426ec8af702d0e080))

## [0.3.0](https://github.com/youmssi/donka/compare/v0.2.2...v0.3.0) (2026-12-17)


### Features

* **app:** let visitors try the public demo and say a free plan may sleep ([#180](https://github.com/youmssi/donka/issues/180)) ([1656399](https://github.com/youmssi/donka/commit/16563993f11a0d06699f31aacfff7e4a8f815fe6))
* **app:** serve the demo's fake bureau from Studio on the public demo ([#182](https://github.com/youmssi/donka/issues/182)) ([9b7bb5e](https://github.com/youmssi/donka/commit/9b7bb5e79c5d755d18a44377d289a4d112d1d425))
* **infra:** add the public demo's wake page ([#183](https://github.com/youmssi/donka/issues/183)) ([6baf30d](https://github.com/youmssi/donka/commit/6baf30d75a6d3e13e12b750b2d5d567593e36607))
* **infra:** reset the public demo nightly and check its journey ([#184](https://github.com/youmssi/donka/issues/184)) ([6a78739](https://github.com/youmssi/donka/commit/6a78739ab926dc7b2115c132572f14590e1189e0))


### Bug Fixes

* **deps:** update ecdsa to 0.17.1 for RUSTSEC-2026-0675 ([#181](https://github.com/youmssi/donka/issues/181)) ([a8d3a03](https://github.com/youmssi/donka/commit/a8d3a0319cfd040ca503bd04b09a4e8c505ea502))
* **web:** move vite to 8.3.7 for GHSA-p4f5-76q4-ffq7 ([#187](https://github.com/youmssi/donka/issues/187)) ([474b69e](https://github.com/youmssi/donka/commit/474b69ec63d5e20f58060bc6e4e07373e8fe6013))


### Performance

* **db:** measure the decision log on PostgreSQL 17 and 18 ([#178](https://github.com/youmssi/donka/issues/178)) ([51ca5ad](https://github.com/youmssi/donka/commit/51ca5adeffa999adea2077912cfe344f27b5203d))

## [0.2.2](https://github.com/youmssi/donka/compare/v0.2.1...v0.2.2) (2026-12-13)


### Bug Fixes

* **infra:** attach the offline bundle before the release is published ([#170](https://github.com/youmssi/donka/issues/170)) ([041014f](https://github.com/youmssi/donka/commit/041014f705b782822e56e612043ad22a6561b576))

## [0.2.1](https://github.com/youmssi/donka/compare/v0.2.0...v0.2.1) (2026-12-12)


### Bug Fixes

* **app:** verify the Runtime's images with the Runtime's own key ([#162](https://github.com/youmssi/donka/issues/162)) ([a3d2c97](https://github.com/youmssi/donka/commit/a3d2c973fb02a2b027f5a57abf61d935909161d0))
* **infra:** keep the offline bundle's path alone on stdout ([#164](https://github.com/youmssi/donka/issues/164)) ([58d1d9d](https://github.com/youmssi/donka/commit/58d1d9dabea616d92d76f5dd687b05871b597b86))

## [0.2.0](https://github.com/youmssi/donka/compare/v0.1.0...v0.2.0) (2026-12-11)


### Features

* **analysis:** compare proposed decisions with production ([#116](https://github.com/youmssi/donka/issues/116)) ([6d30183](https://github.com/youmssi/donka/commit/6d30183d49bb0c034d2b57a0bd02a0e6a730cc4c))
* **analysis:** watch the decision mix and population stability ([#126](https://github.com/youmssi/donka/issues/126)) ([7f4f7d0](https://github.com/youmssi/donka/commit/7f4f7d048d4ba96964cbafe5ba5d29683ee4eaa3))
* **app:** donka-admin doctor ([#79](https://github.com/youmssi/donka/issues/79)) ([cb64d3d](https://github.com/youmssi/donka/commit/cb64d3dc89d27a7f8f3a8fda5d4255bda6123d6b))
* **app:** export traces and request metrics over OTLP when asked ([c1777c4](https://github.com/youmssi/donka/commit/c1777c4884e014b2ae64a6b689a3cc8f28f5d05a))
* **app:** export traces and request metrics over OTLP when asked ([3fec037](https://github.com/youmssi/donka/commit/3fec03720629a20eed3c7f05db069e62018e52b2))
* **app:** licence file for Studio ([#70](https://github.com/youmssi/donka/issues/70)) ([58dfb89](https://github.com/youmssi/donka/commit/58dfb89dbdbd678cc5c4c39cb752f85ef92650c7))
* **app:** modules on and off within the licence, and the support bundle ([#81](https://github.com/youmssi/donka/issues/81)) ([6e5a3d1](https://github.com/youmssi/donka/commit/6e5a3d17c393400ca83f17a777765ed0b1f04dfb))
* **app:** read secret settings from files ([#67](https://github.com/youmssi/donka/issues/67)) ([4078085](https://github.com/youmssi/donka/commit/4078085f88d0c2d7dd13ee1abe3b2438f28b199c))
* **app:** report the running version ([#8](https://github.com/youmssi/donka/issues/8)) ([39aacc7](https://github.com/youmssi/donka/commit/39aacc767d7f8db9294b1dc527a20465566589f4))
* **approval:** require justification for protected fields ([#113](https://github.com/youmssi/donka/issues/113)) ([59284bd](https://github.com/youmssi/donka/commit/59284bdf6fb821655b754a0aea5e49ec3c98f98d))
* **app:** serve the installed API in Scalar ([46f8158](https://github.com/youmssi/donka/commit/46f8158e7ac9f3c4997438be829c1f7909171ab1))
* **app:** setup assistant, donka.yaml and secrets as files ([#78](https://github.com/youmssi/donka/issues/78)) ([8dd43f6](https://github.com/youmssi/donka/commit/8dd43f687d797b8990e6dddcbb8bc3003b31cc5c))
* **app:** tell administrators when a newer Donka release is published ([#75](https://github.com/youmssi/donka/issues/75)) ([44c9cc8](https://github.com/youmssi/donka/commit/44c9cc8a48d40180e84d639ef21f1f149a60fd36))
* **audit:** append-only audit log with owner filters and CSV export ([#13](https://github.com/youmssi/donka/issues/13)) ([51f4c1f](https://github.com/youmssi/donka/commit/51f4c1ff07ad4a802879991d165fe06ec10f9423))
* **connectors:** warn about connectors the installation's Runtime would refuse ([#91](https://github.com/youmssi/donka/issues/91)) ([06f472c](https://github.com/youmssi/donka/commit/06f472cd354bad79a87ebe4dd0b59d3da8fd7324))
* **contract:** ask a question only for some answers to an earlier one ([#149](https://github.com/youmssi/donka/issues/149)) ([8ac9458](https://github.com/youmssi/donka/commit/8ac9458bc96643d5412b8ddb5c8d8b5763c7fd24))
* **db:** persistent storage with migrations and readiness ([#3](https://github.com/youmssi/donka/issues/3)) ([267d7c2](https://github.com/youmssi/donka/commit/267d7c28e48f1072e569d47700d108d23886ac90))
* **decision-log:** explain a logged decision in plain language ([#26](https://github.com/youmssi/donka/issues/26)) ([c6d2b1c](https://github.com/youmssi/donka/commit/c6d2b1c427d1ec2082409862450a33645f269d0d))
* **decision-log:** group portfolio evaluations by batch ([c83fb30](https://github.com/youmssi/donka/commit/c83fb30baadf893a2e092071c707b936632b1201))
* **decision-log:** keep decision records in monthly partitions ([#64](https://github.com/youmssi/donka/issues/64)) ([ccc8e85](https://github.com/youmssi/donka/commit/ccc8e85029a81f2be7cf459a99293081d74fbde0))
* **decision-log:** receive the requests Fieldkit sends and let members open them ([#156](https://github.com/youmssi/donka/issues/156)) ([20d34ba](https://github.com/youmssi/donka/commit/20d34ba5a28d9717d2d965c26019abf8d7432c04))
* **decision-log:** record, search and replay every Runtime decision ([#25](https://github.com/youmssi/donka/issues/25)) ([da38df0](https://github.com/youmssi/donka/commit/da38df0596084b54a27b5f3a145eb03052942353))
* **decision-log:** rights of the people decisions are about ([#65](https://github.com/youmssi/donka/issues/65)) ([b389067](https://github.com/youmssi/donka/commit/b389067bc8fe2edfc010ab15fdeb5c6c6eff53e8))
* **decision-log:** rotate the decision-log key without losing records ([8db3a04](https://github.com/youmssi/donka/commit/8db3a04ee14660e3a3b43a35173fa48810d473b6))
* **decision-log:** rotate the decision-log key without losing records ([3919fc9](https://github.com/youmssi/donka/commit/3919fc94eed2291343d53dfa6088855bbc7280f8))
* **decision:** connectors authenticate with OAuth2 or mutual TLS ([#66](https://github.com/youmssi/donka/issues/66)) ([48798e0](https://github.com/youmssi/donka/commit/48798e048eeea816a089bc8d336870e34f10a862))
* **decision:** find gaps and overlaps in decision tables ([#63](https://github.com/youmssi/donka/issues/63)) ([dd60a3b](https://github.com/youmssi/donka/commit/dd60a3be52798502dfc866c9feccd11b5f9b34c5))
* **decision:** immutable versions with history, diff and restore ([#16](https://github.com/youmssi/donka/issues/16)) ([37e3fa2](https://github.com/youmssi/donka/commit/37e3fa2436dc540baacdcf8f6f3186cf26b2bf7d))
* **decision:** refuse contracts that hold a card number ([#95](https://github.com/youmssi/donka/issues/95)) ([dc3229d](https://github.com/youmssi/donka/commit/dc3229d88e72b1eb2367764c344d92bd8ecd1d65))
* **decision:** store decisions per project, edit them with autosave, simulate with siblings ([#15](https://github.com/youmssi/donka/issues/15)) ([23244fa](https://github.com/youmssi/donka/commit/23244fa5ac49c8bc82b05f0f06d189677a91e00f))
* **decision:** test scenarios that run on every version ([#17](https://github.com/youmssi/donka/issues/17)) ([cab5bed](https://github.com/youmssi/donka/commit/cab5beddc77625ee615706a156558ce7d594e9b4))
* **engine:** connector nodes in the editor and the simulator ([#24](https://github.com/youmssi/donka/issues/24)) ([1445b4f](https://github.com/youmssi/donka/commit/1445b4f0923705889365f85decc581896607aa7a))
* **engine:** input contract checks, contract diff and contract files ([57b4c8e](https://github.com/youmssi/donka/commit/57b4c8ec9485c8d3d6daa6c84b95f7dd6e9fb9b1))
* **engine:** one input contract for the rules and the form ([8fd49ed](https://github.com/youmssi/donka/commit/8fd49ed9d4e8b12310cbdd59d8f0cefd0a1e7f7a))
* **engine:** zen-engine 2.1.6 ([#62](https://github.com/youmssi/donka/issues/62)) ([ba5bf36](https://github.com/youmssi/donka/commit/ba5bf36b5652b4eb144656715ee917f0284d576f))
* first-run assistant in the browser and the organisation's name ([#80](https://github.com/youmssi/donka/issues/80)) ([9ecf1fe](https://github.com/youmssi/donka/commit/9ecf1fe659cd71e0ed694343a437cb6951aa28e8))
* first-run onboarding (Get started checklist, guided tours) ([#44](https://github.com/youmssi/donka/issues/44)) ([f8eaae2](https://github.com/youmssi/donka/commit/f8eaae2b8f7e2bdc777e404b40250ca3b3a237dd))
* **identity:** add OIDC sign-in ([fd55b20](https://github.com/youmssi/donka/commit/fd55b201b3d4a64c0bb5b8f03d4e8d28999d6f6e))
* **identity:** invite teammates and reset passwords by email ([#7](https://github.com/youmssi/donka/issues/7)) ([6c69bad](https://github.com/youmssi/donka/commit/6c69bad5449019eaf871e2288b12361c26fdef7b))
* **identity:** People page to invite and follow Studio accounts ([#12](https://github.com/youmssi/donka/issues/12)) ([be12e39](https://github.com/youmssi/donka/commit/be12e39bba829e5c41d581f0a21f7375a7679526))
* **identity:** rate limits on sign-in and password reset ([2d96adf](https://github.com/youmssi/donka/commit/2d96adf998e2f5eb5a2dd63f9543613c330a047e))
* **identity:** rate limits on sign-in and password reset ([a002994](https://github.com/youmssi/donka/commit/a002994627e180027c1524d6a490ef60813306f2))
* **identity:** sign in to Studio with sessions, lockout and first-admin setup ([#6](https://github.com/youmssi/donka/issues/6)) ([c1d5292](https://github.com/youmssi/donka/commit/c1d5292665e6c1de07a40b9d8e9c1da34efc725d))
* **identity:** two-step sign-in with an authenticator app ([#61](https://github.com/youmssi/donka/issues/61)) ([24f5395](https://github.com/youmssi/donka/commit/24f539514d13be93f5cd4d38c68034e7319c4f8e))
* **infra:** add signed immutable release candidates ([#107](https://github.com/youmssi/donka/issues/107)) ([4899566](https://github.com/youmssi/donka/commit/48995666938dbc416e955bcd2b2f16df68d63ecd))
* **infra:** demo option, with the retail-credit pack and a fake bureau ([#72](https://github.com/youmssi/donka/issues/72)) ([932fd19](https://github.com/youmssi/donka/commit/932fd19ba88821c4e32537b247af7bd57390ed9e))
* **infra:** donka-admin upgrade, verified, backed up and rolled back ([#74](https://github.com/youmssi/donka/issues/74)) ([056374a](https://github.com/youmssi/donka/commit/056374accbeb25a3c4e678febacb9e3dca6a5065))
* **infra:** donka.yaml lists where connector secrets may go ([#90](https://github.com/youmssi/donka/issues/90)) ([1032c77](https://github.com/youmssi/donka/commit/1032c775fefb7c9cbdd73906cd44af462f483abc))
* **infra:** install Donka with one command ([04c64f7](https://github.com/youmssi/donka/commit/04c64f731c4266a8fda201a22ff119dcee9cd99e))
* **infra:** install Donka with one command ([bc4f157](https://github.com/youmssi/donka/commit/bc4f157ad8e8056d031515eb1105842f0db66d3c))
* **infra:** install from the published images in one command ([#71](https://github.com/youmssi/donka/issues/71)) ([bc7f619](https://github.com/youmssi/donka/commit/bc7f619535e59ec6c0f44a1f9125f1f97fba6497))
* **infra:** unattended upgrades for staging and demo installations ([#76](https://github.com/youmssi/donka/issues/76)) ([5623d9e](https://github.com/youmssi/donka/commit/5623d9e0a099910876fa120850ec571ea20c2bf9))
* **licence:** trust Donka's licence key ([#158](https://github.com/youmssi/donka/issues/158)) ([d6120dc](https://github.com/youmssi/donka/commit/d6120dcda31e6b9b50503e5948700cbb2506f19a))
* **pack:** import, duplicate and export projects as packs ([d2c3c48](https://github.com/youmssi/donka/commit/d2c3c48988ddf2fa9ef6bcc86515e6ecac226882))
* **pack:** import, duplicate and export projects as packs ([5892d7c](https://github.com/youmssi/donka/commit/5892d7c1bbef517941237addcd34c75c53f1bd5c))
* **pack:** KYC risk rating and mobile money limits packs ([bde3d3c](https://github.com/youmssi/donka/commit/bde3d3cb18f398b93a0173f7e504a1aff18f3787))
* **packs:** credit starter packs for Cameroon (XAF) ([819c5c9](https://github.com/youmssi/donka/commit/819c5c9bef8656f272680ddf9b80f9ff57c1bc4b))
* **packs:** credit starter packs for Cameroon (XAF) ([b93a223](https://github.com/youmssi/donka/commit/b93a22354d6bebb1b97de99db9f450adc7dc048a))
* **project:** projects, members and roles with list, settings and members screens ([#11](https://github.com/youmssi/donka/issues/11)) ([95cd643](https://github.com/youmssi/donka/commit/95cd6433c0cc2e1a9bbb9d1c16be53a81f14d471))
* **release:** CI pipelines pull release artifacts through rules sync ([71c22b2](https://github.com/youmssi/donka/commit/71c22b2a1f18ba10e8789ef5d49da2462a7667ba))
* **release:** CI pipelines pull release artifacts through rules sync (DNK-20) ([570db42](https://github.com/youmssi/donka/commit/570db428b67ff518e1574803ba19acd7711323d6))
* **release:** export a release as a policy document for auditors ([#127](https://github.com/youmssi/donka/issues/127)) ([41b527e](https://github.com/youmssi/donka/commit/41b527e42ffaef46203ece8ea78a65bcedf774a0))
* **release:** production needs a second owner's approval ([#21](https://github.com/youmssi/donka/issues/21)) ([a64c7e7](https://github.com/youmssi/donka/commit/a64c7e718e78d2d492a4ed81418e6bac48565f29))
* **release:** releases, environments and runtime tokens ([#20](https://github.com/youmssi/donka/issues/20)) ([4eb0faa](https://github.com/youmssi/donka/commit/4eb0faa02ff638bb0ad1546adc96f7f3cc6ad27b))
* **release:** roll production back to an approved release ([#23](https://github.com/youmssi/donka/issues/23)) ([67572c2](https://github.com/youmssi/donka/commit/67572c23a8dbb8a20cd51822efa4af8f385aca70))
* **release:** schedule a production release to take effect on a date ([#130](https://github.com/youmssi/donka/issues/130)) ([279b18a](https://github.com/youmssi/donka/commit/279b18a897e67cfdebb88d8d8c18e8e858f7a6cc))
* **release:** sign published artifacts with the installation key ([#94](https://github.com/youmssi/donka/issues/94)) ([c31f172](https://github.com/youmssi/donka/commit/c31f172228bfa443fd429f3dc640e5d593ebc95f))
* **web:** import a pack, duplicate or export a project ([908a831](https://github.com/youmssi/donka/commit/908a831d63dc2b146b0e602c2050dcb95dfbdd84))
* **web:** input fields editor, save warnings and contract review ([a6273bd](https://github.com/youmssi/donka/commit/a6273bd4db6c7cbdb5e8c683f1af7dda82b3c6ce))
* **web:** publish a decision's portal entry with its contract ([#148](https://github.com/youmssi/donka/issues/148)) ([20c08a5](https://github.com/youmssi/donka/commit/20c08a52ceac49b173dc2f2bb205689e0cbafb73))
* **web:** sidebar workspace and one shadcn component system ([#14](https://github.com/youmssi/donka/issues/14)) ([a4da962](https://github.com/youmssi/donka/commit/a4da9620f97bf8654b1376f87d660e0c83ad1dd6))
* **web:** Studio web foundation with sign-in, password pages, EN/FR and themes ([#9](https://github.com/youmssi/donka/issues/9)) ([37457e0](https://github.com/youmssi/donka/commit/37457e0fb4b50fa673297a6cdd8c60493f7db00f))
* **web:** the Donka logo family replaces the "D" placeholder ([c6a181b](https://github.com/youmssi/donka/commit/c6a181b1b9807c21f4f20745e05c419ccdac7f38))
* **web:** the Donka logo family replaces the "D" placeholder ([c16e7b6](https://github.com/youmssi/donka/commit/c16e7b688078a97318b3ea52f7e486c85437b900))


### Bug Fixes

* **app:** prevent invitation and deployment transaction races ([3ba5c2d](https://github.com/youmssi/donka/commit/3ba5c2dcc0494ecf6f88a0b1fe3e3335328c6137))
* **app:** send browser security headers ([#92](https://github.com/youmssi/donka/issues/92)) ([05727a6](https://github.com/youmssi/donka/commit/05727a6b5d6006b410633e6d72a5da0d8e8125a4))
* **decision-log:** two races that failed CI on develop ([#69](https://github.com/youmssi/donka/issues/69)) ([3125ea2](https://github.com/youmssi/donka/commit/3125ea266a84d8e23045c8fd9aa766bef265abfe))
* **deps:** lettre 0.11.26 for RUSTSEC-2026-0665 to 0669 ([#150](https://github.com/youmssi/donka/issues/150)) ([78c78d7](https://github.com/youmssi/donka/commit/78c78d7d74989f1692dd8f5d09ecce9fa0d694be))
* **deps:** Next.js 16.4.6 for the 16.4.4 and earlier advisories ([#153](https://github.com/youmssi/donka/issues/153)) ([5b7b12b](https://github.com/youmssi/donka/commit/5b7b12b5a6a90f958208ebdc80a3c4368ca89ebf))
* **engine:** function nodes cannot reach the network ([#89](https://github.com/youmssi/donka/issues/89)) ([6a0f36a](https://github.com/youmssi/donka/commit/6a0f36a1c3269a40d8d4b5a9073f2d9550b5bc25))
* **engine:** take the engine revision that compiles against serde_json 1.0.157 ([b7c0c61](https://github.com/youmssi/donka/commit/b7c0c612ef0a8f5b13bbaf6a8313c35b533c6131))
* **engine:** take the engine revision that compiles against serde_json 1.0.157 ([7f099d3](https://github.com/youmssi/donka/commit/7f099d3bf4c871f069de5fe1d9fe682b7ed33f70))
* **engine:** take the engine revision with the import fix ([dcd03ec](https://github.com/youmssi/donka/commit/dcd03ec1ff237d4b9760befe4d34f3192c99f5ca))
* **identity:** sign out in one navigation ([#143](https://github.com/youmssi/donka/issues/143)) ([5a0c887](https://github.com/youmssi/donka/commit/5a0c88789b3c070629efd69065834af822ef6dc9))
* **infra:** add Studio image verification key ([#104](https://github.com/youmssi/donka/issues/104)) ([ab921a4](https://github.com/youmssi/donka/commit/ab921a4a14a3832a805a436cbad291f3ccebede8))
* **infra:** calibrate the throughput gate to its measured spread ([#118](https://github.com/youmssi/donka/issues/118)) ([708a7a0](https://github.com/youmssi/donka/commit/708a7a09363d56ac6e5d29d18d78a5eea291aa07))
* **infra:** repair the signed candidate release path ([#122](https://github.com/youmssi/donka/issues/122)) ([d4c8b11](https://github.com/youmssi/donka/commit/d4c8b11f40882fd62d4418885b20aa8b0ae8978f))
* **infra:** restrict Scorecard to the default branch ([d4baf1b](https://github.com/youmssi/donka/commit/d4baf1b9bd542b8aefc999f2053a0d5225339275))
* **infra:** run the Studio image on the same Debian release it is built on ([bfd304e](https://github.com/youmssi/donka/commit/bfd304e7cfecf9ee160ad1d9de6e54f216e4931d))
* **infra:** select OCI tags for image publishing ([6258a78](https://github.com/youmssi/donka/commit/6258a781555f2d8517933413eff86eb2978ec0cb))
* **install:** publish Studio and the Runtime on localhost by default ([#93](https://github.com/youmssi/donka/issues/93)) ([c87616c](https://github.com/youmssi/donka/commit/c87616c41e5318f2d51a6f34e1a302f42417039a))
* **pack:** send the key and name of an imported pack file in its query string ([4cc7ed1](https://github.com/youmssi/donka/commit/4cc7ed18081a542b72841c0e062d8485235e13ac))
* **security:** except the unused OpenSSL findings until the base rebuilds ([#134](https://github.com/youmssi/donka/issues/134)) ([b72b338](https://github.com/youmssi/donka/commit/b72b33849dc9ad8f6b20168a5fe87821b690fde6))
* **security:** pin unzipper and except the unused glibc charset finding ([29def94](https://github.com/youmssi/donka/commit/29def94cac57a0056ce8cc44bb75ded293d06076))
* **security:** update cross-spawn and ws to the patched releases ([#131](https://github.com/youmssi/donka/issues/131)) ([8cab298](https://github.com/youmssi/donka/commit/8cab298aea3730d5760067777f3f2cd66d81c3e0))
* **security:** update rustls to the patched release ([#117](https://github.com/youmssi/donka/issues/117)) ([167b065](https://github.com/youmssi/donka/commit/167b06517cf4c7ad0b524e615088b81f815cc5f7))
* **security:** update the signing crates to the patched release ([#128](https://github.com/youmssi/donka/issues/128)) ([4eb9d67](https://github.com/youmssi/donka/commit/4eb9d675a78035bcb30b7c5180d57f53685280ec))
* **security:** update url to the patched release ([#123](https://github.com/youmssi/donka/issues/123)) ([5e55bbf](https://github.com/youmssi/donka/commit/5e55bbf68a12aa65d2953e06190fcb87261692f0))
* **web:** contain record payloads and verify live workflows ([af42b87](https://github.com/youmssi/donka/commit/af42b87465ae086944a13cb0ede18c5b3557cf8d))
* **web:** guard form hydration and verify live journeys ([a5dfb00](https://github.com/youmssi/donka/commit/a5dfb0095d08c56aa873540a66e7c08c1f7e4570))
* **web:** keep environment paths inside mobile cards ([#47](https://github.com/youmssi/donka/issues/47)) ([5734ef9](https://github.com/youmssi/donka/commit/5734ef9c4be35ce5f126365691ff097b5aa6439b))
* **web:** keep rule simulation usable on phones ([503cc54](https://github.com/youmssi/donka/commit/503cc5416a257898a79fa89ae0be502a22b33994))
* **web:** show and hide passwords in shared fields ([#46](https://github.com/youmssi/donka/issues/46)) ([1c97409](https://github.com/youmssi/donka/commit/1c97409a26968f7b318df72e2685e9c4aedf3786))
* **web:** wait for the editor graph before starting tours ([e1ca68a](https://github.com/youmssi/donka/commit/e1ca68a0a481afbbd1428bb2c5d2d877e15f3f1c))


### Performance

* **infra:** sample Runtime throughput repeatedly ([5cc5d22](https://github.com/youmssi/donka/commit/5cc5d222189c7a2990fa40cb4f73b07f0f88a19b))
