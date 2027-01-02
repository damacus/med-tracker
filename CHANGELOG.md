# Changelog

## [0.6.26](https://github.com/damacus/med-tracker/compare/v0.6.25...v0.6.26) (2027-01-02)


### Bug Fixes

* **deps:** update rust crate oauth2 to v5.1.0 ([#3584](https://github.com/damacus/med-tracker/issues/3584)) ([0766930](https://github.com/damacus/med-tracker/commit/076693010d2e3d2ea6c00d22e4ca3650af3ad572))
* **deps:** update rust crate reqwest to v0.13.6 ([#3592](https://github.com/damacus/med-tracker/issues/3592)) ([4fc74d6](https://github.com/damacus/med-tracker/commit/4fc74d617fd63642499197959089cc24277a711c))

## [0.6.25](https://github.com/damacus/med-tracker/compare/v0.6.24...v0.6.25) (2026-12-30)


### Bug Fixes

* resume passkey enrolment after sign-in ([5b30656](https://github.com/damacus/med-tracker/commit/5b306560cade0019ca0c93907d52505b9cbb1ae1))

## [0.6.24](https://github.com/damacus/med-tracker/compare/v0.6.23...v0.6.24) (2026-12-29)


### Features

* **android:** manage daily doses and schedules ([#3574](https://github.com/damacus/med-tracker/issues/3574)) ([331ff93](https://github.com/damacus/med-tracker/commit/331ff9339df1da0dc3a22989d458a57519128ad9))
* import health readings from photos ([#3582](https://github.com/damacus/med-tracker/issues/3582)) ([722b28f](https://github.com/damacus/med-tracker/commit/722b28f0f7710d04f1e6eb17e8f82b0e0e5a1f67))
* support Bonjour discovery and desktop QR setup ([#3578](https://github.com/damacus/med-tracker/issues/3578)) ([5a24072](https://github.com/damacus/med-tracker/commit/5a24072cabf908e87e2f9e9b887ee98cf54e32f3))
* sync personal Withings health readings ([#3572](https://github.com/damacus/med-tracker/issues/3572)) ([3df5d6b](https://github.com/damacus/med-tracker/commit/3df5d6bbccd6ee8b2cf860e1062f982b7d87d303))


### Bug Fixes

* confirm monitor units before suggesting pressure and explain photo PDF limits ([#3585](https://github.com/damacus/med-tracker/issues/3585)) ([46aef08](https://github.com/damacus/med-tracker/commit/46aef0863581cdfb41bfdb243db5f508cfbd1b19))
* **dashboard:** keep dose and stock controls usable ([#3586](https://github.com/damacus/med-tracker/issues/3586)) ([3ed36eb](https://github.com/damacus/med-tracker/commit/3ed36eb67d7045cd179d48c180215e92fb064268))
* **deps:** update rust crate quick-xml to v0.43.0 ([#3487](https://github.com/damacus/med-tracker/issues/3487)) ([94c2812](https://github.com/damacus/med-tracker/commit/94c2812e57a11e9318ce2f0151f0fdcd0c64c3ee))
* **ui:** correct form feedback and mobile layouts ([#3588](https://github.com/damacus/med-tracker/issues/3588)) ([63c4e54](https://github.com/damacus/med-tracker/commit/63c4e54fb0fd7ce0fe4c47cf876d87883dc44408))


### Performance Improvements

* return a Health overview fragment when switching people ([#3589](https://github.com/damacus/med-tracker/issues/3589)) ([5a0b69e](https://github.com/damacus/med-tracker/commit/5a0b69eebd031d7b1f53ac6b940938002999659b))

## [0.6.23](https://github.com/damacus/med-tracker/compare/v0.6.22...v0.6.23) (2026-12-28)


### Features

* **health:** show personal weight trends on the dashboard and Weight page ([#3563](https://github.com/damacus/med-tracker/issues/3563)) ([4f4e92c](https://github.com/damacus/med-tracker/commit/4f4e92c52056d0829cff5c88d440e0d45218fcf1))


### Bug Fixes

* **health:** show weight without daily targets ([#3562](https://github.com/damacus/med-tracker/issues/3562)) ([015093f](https://github.com/damacus/med-tracker/commit/015093fcbb4828d89d6753e984a1f43f7a87b233))
* **profile:** explain avatar and upload failures ([#3560](https://github.com/damacus/med-tracker/issues/3560)) ([75e1898](https://github.com/damacus/med-tracker/commit/75e1898725e52d9e804de6c9c36a4705e4d6fee4))
* **profile:** explain provider linking failures ([#3559](https://github.com/damacus/med-tracker/issues/3559)) ([423e49e](https://github.com/damacus/med-tracker/commit/423e49edfab1c46d01f9a4e5598b54622e34ddd6))
* **profile:** keep Gravatar saves working across requests ([#3564](https://github.com/damacus/med-tracker/issues/3564)) ([74e3929](https://github.com/damacus/med-tracker/commit/74e392997d4c98a363984ae52d731e9b163acbbd))

## [0.6.22](https://github.com/damacus/med-tracker/compare/v0.6.21...v0.6.22) (2026-12-27)


### Features

* **android:** add biometric app lock ([#3552](https://github.com/damacus/med-tracker/issues/3552)) ([35b7dde](https://github.com/damacus/med-tracker/commit/35b7ddece72554dd1c52732c08f60468326cf907))
* **dashboard:** confirm Skip in place and reflow long next doses ([#3555](https://github.com/damacus/med-tracker/issues/3555)) ([dabff79](https://github.com/damacus/med-tracker/commit/dabff796bfbfa039961d62865486093fee57896c))
* **health:** add customisable dashboard tiles ([#3557](https://github.com/damacus/med-tracker/issues/3557)) ([ac5553b](https://github.com/damacus/med-tracker/commit/ac5553b2352760ae531675748c8ae69c61762600))


### Bug Fixes

* **profile:** repair avatars, sign-in and push ([#3558](https://github.com/damacus/med-tracker/issues/3558)) ([e1640e6](https://github.com/damacus/med-tracker/commit/e1640e6dd381cd4696bca5bf6d2467e5d237e165))
* **ui:** fade the next dose panel after a confirmed save ([#3554](https://github.com/damacus/med-tracker/issues/3554)) ([5cceb1e](https://github.com/damacus/med-tracker/commit/5cceb1e9aa562cfd987c3165bc797c91a709565e))
* **ui:** keep header controls reachable with enlarged text ([#3556](https://github.com/damacus/med-tracker/issues/3556)) ([f4f691f](https://github.com/damacus/med-tracker/commit/f4f691f447e99a227477bab16f994fb98b42776a))

## [0.6.21](https://github.com/damacus/med-tracker/compare/v0.6.20...v0.6.21) (2026-12-26)


### Features

* **health:** open personal overview and switch people in place ([dce27aa](https://github.com/damacus/med-tracker/commit/dce27aad531e7b9627f72db88efec64161393ddf))
* **health:** record illnesses and suspected side effects in context ([510c120](https://github.com/damacus/med-tracker/commit/510c1209ab8f5d90348c7a8fa1666568b7f44c72))
* **health:** record weight in a dialog and refresh the chart ([5840f62](https://github.com/damacus/med-tracker/commit/5840f621e53d95dc088c764f1979cdbea0aca896))
* **reports:** distinguish current refills from weekly activity ([#3528](https://github.com/damacus/med-tracker/issues/3528)) ([a3c3604](https://github.com/damacus/med-tracker/commit/a3c3604b45a94b2f2fd9ae162964dec314cff900))


### Bug Fixes

* **deps:** update rust crate zip to v9.10.1 ([#3483](https://github.com/damacus/med-tracker/issues/3483)) ([550f306](https://github.com/damacus/med-tracker/commit/550f3066d5410ea12eb16638c099c5a83346ad8b))
* **health:** preserve breadcrumb ancestry and return context ([a4d9389](https://github.com/damacus/med-tracker/commit/a4d938997aad3b83ec6f1856711ebdf3664ffbde))
* **health:** preserve context and verify saves ([c28a8fc](https://github.com/damacus/med-tracker/commit/c28a8fc807879c4867872e5d0ef700bb2e867aaf))
* **health:** retain referral and event context ([#3543](https://github.com/damacus/med-tracker/issues/3543)) ([4b5a332](https://github.com/damacus/med-tracker/commit/4b5a332f4b4643a8d27f8dd891f45b74659bbb94))
* rank exact medication matches first ([#3484](https://github.com/damacus/med-tracker/issues/3484)) ([b07b0e3](https://github.com/damacus/med-tracker/commit/b07b0e3fe4d614b1e3d8986cf67431d3c3c545fb))
* **ui:** align medication, review and report controls with DaisyUI ([#3550](https://github.com/damacus/med-tracker/issues/3550)) ([28a299d](https://github.com/damacus/med-tracker/commit/28a299d773456d6156a1f485c8bad25f757c2ada))
* **ui:** clarify location actions and name the location before deletion ([#3533](https://github.com/damacus/med-tracker/issues/3533)) ([4cd79c0](https://github.com/damacus/med-tracker/commit/4cd79c075bb506499e17c89e11a6be6be0ded487))
* **ui:** distinguish inventory links by medicine and standardise card actions ([#3532](https://github.com/damacus/med-tracker/issues/3532)) ([dde387a](https://github.com/damacus/med-tracker/commit/dde387aa72be3e7594e2becfe771671f6c604511))
* **ui:** identify dose options in actions and delete confirmations ([#3541](https://github.com/damacus/med-tracker/issues/3541)) ([1042094](https://github.com/damacus/med-tracker/commit/10420945900241f4354bc4e5c2ef748210d0aa06))
* **ui:** prioritise completion on follow-up task cards ([#3540](https://github.com/damacus/med-tracker/issues/3540)) ([f2687a9](https://github.com/damacus/med-tracker/commit/f2687a9114ceca3bd518f7c2b8ae6c7e1fdf11c9))
* **ui:** restore native buttons and navigation across administration and shared views ([#3549](https://github.com/damacus/med-tracker/issues/3549)) ([842a577](https://github.com/damacus/med-tracker/commit/842a57746925f95ba9c5e48d2cc141c2510d1838))
* **ui:** restore native DaisyUI button geometry across shared layouts ([#3544](https://github.com/damacus/med-tracker/issues/3544)) ([b3f229c](https://github.com/damacus/med-tracker/commit/b3f229c3fe6942b44645ac7618015beb82e7ba99))
* **ui:** simplify condition actions and remove duplicate navigation ([#3534](https://github.com/damacus/med-tracker/issues/3534)) ([2bbf45f](https://github.com/damacus/med-tracker/commit/2bbf45fecbbcac657139d435e28faea5b576b493))
* **ui:** standardise episode actions and simplify delete confirmations ([#3537](https://github.com/damacus/med-tracker/issues/3537)) ([ec0e1b1](https://github.com/damacus/med-tracker/commit/ec0e1b1df4784639a77759381c7aa8f2478be471))
* **ui:** use native DaisyUI actions for profile passkeys and authenticator setup ([#3546](https://github.com/damacus/med-tracker/issues/3546)) ([cd7039f](https://github.com/damacus/med-tracker/commit/cd7039f1dd9f583482cce9f3ca5c82440f790215))
* **ui:** use native DaisyUI breadcrumbs throughout MedTracker ([#3529](https://github.com/damacus/med-tracker/issues/3529)) ([da28418](https://github.com/damacus/med-tracker/commit/da28418bbd036b1574bd36ee4f5929b334c25599))
* **ui:** use native DaisyUI fields and actions for sign-in and profile ([#3551](https://github.com/damacus/med-tracker/issues/3551)) ([087b860](https://github.com/damacus/med-tracker/commit/087b860f61e97a7f1f8f8f0f134c85c647d28987))
* **ui:** use native DaisyUI inputs for password and support confirmation ([#3548](https://github.com/damacus/med-tracker/issues/3548)) ([640ee90](https://github.com/damacus/med-tracker/commit/640ee90bbc4d3c2489444eb456f80a18e0f08f8d))
* **ui:** use primary save actions in condition and health event forms ([#3545](https://github.com/damacus/med-tracker/issues/3545)) ([cfa384d](https://github.com/damacus/med-tracker/commit/cfa384dc51f7e951318da4003fcddb78c09b3873))


### Performance Improvements

* avoid duplicate medication save redirects ([#3518](https://github.com/damacus/med-tracker/issues/3518)) ([8e74eba](https://github.com/damacus/med-tracker/commit/8e74ebafc1a3e80915448248280595d27ffc7861))
* combine medication write admission reads ([#3515](https://github.com/damacus/med-tracker/issues/3515)) ([a7ceda6](https://github.com/damacus/med-tracker/commit/a7ceda6fc2659d4701c57502ff35ebf82931d0d5))
* coordinate GP appointment and follow-up reads ([#3497](https://github.com/damacus/med-tracker/issues/3497)) ([c49d873](https://github.com/damacus/med-tracker/commit/c49d87342eba36e6faf906c74fa2936a14204937))
* coordinate guardian, sharing and carer recovery reads ([#3502](https://github.com/damacus/med-tracker/issues/3502)) ([5a3a02c](https://github.com/damacus/med-tracker/commit/5a3a02c3611fae19225b142967faf833b1ba4390))
* coordinate measurement and carer page reads ([#3492](https://github.com/damacus/med-tracker/issues/3492)) ([f986a21](https://github.com/damacus/med-tracker/commit/f986a21173d7793e761e32d5fc0586d2e27f52f8))
* coordinate medication detail reads ([#3489](https://github.com/damacus/med-tracker/issues/3489)) ([a2cef27](https://github.com/damacus/med-tracker/commit/a2cef279a57f487de041665337b5ed8f0ba3c475))
* coordinate medication management reads ([#3490](https://github.com/damacus/med-tracker/issues/3490)) ([a09ebda](https://github.com/damacus/med-tracker/commit/a09ebda4b576e1a422a03ffcb36be741df93b2e4))
* coordinate medicine review pages and report reads ([#3494](https://github.com/damacus/med-tracker/issues/3494)) ([4d23c6b](https://github.com/damacus/med-tracker/commit/4d23c6b8b4f10b8e5bc9c3eb114e8385994bc0b0))
* coordinate personal and care history reads ([#3500](https://github.com/damacus/med-tracker/issues/3500)) ([50711aa](https://github.com/damacus/med-tracker/commit/50711aad27eb0b86ab4dcd272b8f10ac59cb3116))
* coordinate platform administration and support reads ([#3501](https://github.com/damacus/med-tracker/issues/3501)) ([6229190](https://github.com/damacus/med-tracker/commit/6229190bbd3371f8293a3f3cb987d34e62d9580c))
* coordinate report and weekly recap reads ([#3496](https://github.com/damacus/med-tracker/issues/3496)) ([0b6fa5c](https://github.com/damacus/med-tracker/commit/0b6fa5c0e479e092d714c8a17b3134ed10784144))
* coordinate treatment and dose history reads ([#3495](https://github.com/damacus/med-tracker/issues/3495)) ([ed1133d](https://github.com/damacus/med-tracker/commit/ed1133d964391406adb5c846ede776660a531ae8))
* defer page reads on medication writes ([f92fc9b](https://github.com/damacus/med-tracker/commit/f92fc9bab881ca88586c8db1b4c7ba8199be5a30))
* defer push checks until notifications open ([#3510](https://github.com/damacus/med-tracker/issues/3510)) ([6a5603e](https://github.com/damacus/med-tracker/commit/6a5603e907b435d8b37bc35c3076b5f751f0ed36))
* isolate avatar image processing ([#3526](https://github.com/damacus/med-tracker/issues/3526)) ([00c1e6d](https://github.com/damacus/med-tracker/commit/00c1e6dcbe935432a45cc7514ceaed37227a9955))
* narrow dashboard fragment translations ([#3525](https://github.com/damacus/med-tracker/issues/3525)) ([35c87ab](https://github.com/damacus/med-tracker/commit/35c87ab7afd1a824dfc2096bd2650b7e00fee1cc))
* reduce medication detail rendering copies ([#3524](https://github.com/damacus/med-tracker/issues/3524)) ([e40ff44](https://github.com/damacus/med-tracker/commit/e40ff4489e217acd2011d300d4cb9dfe8524bc18))
* reduce private portrait queries and recheck the viewer ([#3508](https://github.com/damacus/med-tracker/issues/3508)) ([9812c45](https://github.com/damacus/med-tracker/commit/9812c45d6cf8ad5cb6de3fcc4f30bbd39e90135d))
* reduce request logging overhead ([#3527](https://github.com/damacus/med-tracker/issues/3527)) ([8029289](https://github.com/damacus/med-tracker/commit/8029289ac2e18c9cdb10aade0cbab9672e39fdf4))
* refresh dose options in place ([#3522](https://github.com/damacus/med-tracker/issues/3522)) ([bf15760](https://github.com/damacus/med-tracker/commit/bf157607ab6133c7e3d148da873e46f850876b80))
* return inline medication form fragments ([#3521](https://github.com/damacus/med-tracker/issues/3521)) ([d45dcb1](https://github.com/damacus/med-tracker/commit/d45dcb100d25fe25d89d0b435846d063e131eb69))
* reuse navigation after profile saves ([#3520](https://github.com/damacus/med-tracker/issues/3520)) ([9920f3d](https://github.com/damacus/med-tracker/commit/9920f3db4c4016efbdd0e2db5fc6ca6a437b902a))
* reuse profile reads and verify household access before rendering ([#3499](https://github.com/damacus/med-tracker/issues/3499)) ([acb549a](https://github.com/damacus/med-tracker/commit/acb549a77e7545159d8fefb2116846cc4f406450))
* share health overview, episode and condition reads ([#3491](https://github.com/damacus/med-tracker/issues/3491)) ([5eeb3e0](https://github.com/damacus/med-tracker/commit/5eeb3e045c4093cf9bac4a462561a04012e935dc))
* share household administration reads and recheck displayed cards ([#3503](https://github.com/damacus/med-tracker/issues/3503)) ([7ac492f](https://github.com/damacus/med-tracker/commit/7ac492ffe99303f56f5ff4f781a907b4f0f9ca9f))
* share person form and dashboard fragment reads ([#3504](https://github.com/damacus/med-tracker/issues/3504)) ([398ebe9](https://github.com/damacus/med-tracker/commit/398ebe993722c2debcb58e3e2075601592d5aa12))
* share stock and dosage page reads ([#3488](https://github.com/damacus/med-tracker/issues/3488)) ([29ea433](https://github.com/damacus/med-tracker/commit/29ea4333fac9cccfa86883c2b56fb79d196d59b6))
* skip retired dashboard schedules with ended executions ([#3539](https://github.com/damacus/med-tracker/issues/3539)) ([7b51d71](https://github.com/damacus/med-tracker/commit/7b51d71e2883e3e9f1138ddabed650e5702a92a3))
* streamline dashboard dose refresh ([#3519](https://github.com/damacus/med-tracker/issues/3519)) ([9ff3672](https://github.com/damacus/med-tracker/commit/9ff3672d479fe05f03ce2790cba3cf4862bf8096))
* trim stock adjustment queries ([6c51f14](https://github.com/damacus/med-tracker/commit/6c51f14aeacb2db73095b847c803b1a4d95f9de9))
* verify the initial weight direction chart before reuse ([#3509](https://github.com/damacus/med-tracker/issues/3509)) ([273231c](https://github.com/damacus/med-tracker/commit/273231c27b092ca30b23b8f99288211c6681a818))

## [0.6.20](https://github.com/damacus/med-tracker/compare/v0.6.19...v0.6.20) (2026-12-22)


### Bug Fixes

* cache versioned public assets ([dd32b66](https://github.com/damacus/med-tracker/commit/dd32b6601d5dfb1286b2cbce03519f21f03c591e))
* report owned test Compose projects ([#3471](https://github.com/damacus/med-tracker/issues/3471)) ([5d9bcd5](https://github.com/damacus/med-tracker/commit/5d9bcd5192f046bef4a7cd6c6631c5b616a48b80))
* **web:** clarify weight trends ([#3472](https://github.com/damacus/med-tracker/issues/3472)) ([6e4b586](https://github.com/damacus/med-tracker/commit/6e4b58630b372cb8173ea6ce06d97e4abbdacc45))


### Performance Improvements

* batch person detail reads and verify current shared prescriptions ([#3480](https://github.com/damacus/med-tracker/issues/3480)) ([7763393](https://github.com/damacus/med-tracker/commit/7763393ca4e3288333c3ce5f0fa61904245c9c1c))
* consolidate authenticated episode reads after session locking ([#3473](https://github.com/damacus/med-tracker/issues/3473)) ([4f8cf08](https://github.com/damacus/med-tracker/commit/4f8cf08c510dcfb6898b1cc877d04a3b21e29783))
* consolidate signed-in episode layout queries ([#3474](https://github.com/damacus/med-tracker/issues/3474)) ([b1c34ba](https://github.com/damacus/med-tracker/commit/b1c34ba9812434c6dc90345eed2af19607d620e4))
* coordinate signed-in dashboard reads and recheck clinical access ([#3476](https://github.com/damacus/med-tracker/issues/3476)) ([73b0a66](https://github.com/damacus/med-tracker/commit/73b0a66568bb13d2394835d47808151e9b5b8bf9))
* coordinate signed-in episode reads with live disclosure checks ([#3475](https://github.com/damacus/med-tracker/issues/3475)) ([70136af](https://github.com/damacus/med-tracker/commit/70136afed62d5111332cf32fcf3eba60adec445a))
* coordinate signed-in search and recheck visible results ([#3479](https://github.com/damacus/med-tracker/issues/3479)) ([91215d9](https://github.com/damacus/med-tracker/commit/91215d9b25774a0b04e80856f9cbb812a65d732a))
* keep treatment cards typed ([#3469](https://github.com/damacus/med-tracker/issues/3469)) ([90f3354](https://github.com/damacus/med-tracker/commit/90f3354119b7370f428f6b2f4a17c5e1b1b299ca))
* share inventory, locations and navigation reads with live access checks ([#3478](https://github.com/damacus/med-tracker/issues/3478)) ([de610d6](https://github.com/damacus/med-tracker/commit/de610d6b1d2ed901e3faf4294a706ff3a978e749))
* share live admission and batch People and Health reads ([#3477](https://github.com/damacus/med-tracker/issues/3477)) ([22b28b7](https://github.com/damacus/med-tracker/commit/22b28b70522bde07f9402e81b72147343803af15))

## [0.6.19](https://github.com/damacus/med-tracker/compare/v0.6.18...v0.6.19) (2026-12-22)


### Features

* **android:** track private referrals in Health ([#3391](https://github.com/damacus/med-tracker/issues/3391)) ([4e099d7](https://github.com/damacus/med-tracker/commit/4e099d735e7e934d333f7621172c5a64346fec81))
* capture condition consultation details separately from reporting provenance ([#3431](https://github.com/damacus/med-tracker/issues/3431)) ([f2651e1](https://github.com/damacus/med-tracker/commit/f2651e189d3a042179303dae979ce2b5eb509749))
* let guardians manage a minor’s referrals ([#3414](https://github.com/damacus/med-tracker/issues/3414)) ([7aaf5b6](https://github.com/damacus/med-tracker/commit/7aaf5b693ea3f48348a02165acb02e2be1e29c75))
* let guardians manage care sharing across households ([#3430](https://github.com/damacus/med-tracker/issues/3430)) ([e8c7d77](https://github.com/damacus/med-tracker/commit/e8c7d777aa3856f9ee014008daf0de1b53fa53c5))
* let people rename their own passkeys ([#3432](https://github.com/damacus/med-tracker/issues/3432)) ([5514311](https://github.com/damacus/med-tracker/commit/5514311506e0085c6267d4c0f125b93c1e689f7a))
* preserve fulfilled medicine labels in linked GP history and portable exports ([#3442](https://github.com/damacus/med-tracker/issues/3442)) ([8b32809](https://github.com/damacus/med-tracker/commit/8b32809f110ecd4f71de5adf81f535358de6e6b5))
* preserve selected care actions on dated episode updates ([#3437](https://github.com/damacus/med-tracker/issues/3437)) ([2e48027](https://github.com/damacus/med-tracker/commit/2e48027f5584f7a99932e68abb6ec7f5da21f78e))
* preview existing medicine assignments in setup ([#3453](https://github.com/damacus/med-tracker/issues/3453)) ([4c096cb](https://github.com/damacus/med-tracker/commit/4c096cb827c0e42ad9bd63531e2d70b11d7eee9b))
* **reports:** add private follow-up plans ([#3388](https://github.com/damacus/med-tracker/issues/3388)) ([50b5971](https://github.com/damacus/med-tracker/commit/50b5971281f4f4945416faa655a7047a7d410d0f))
* **reports:** include relevant conditions in GP history PDFs ([#3435](https://github.com/damacus/med-tracker/issues/3435)) ([d4f9c68](https://github.com/damacus/med-tracker/commit/d4f9c68f008e4a062648eaacb02fcb8229f93766))
* **reports:** prepare and publish GP appointment briefs ([#3397](https://github.com/damacus/med-tracker/issues/3397)) ([8543804](https://github.com/damacus/med-tracker/commit/85438049370e13ccae4e1ff33f8cb796571a2cce))
* **reports:** show dated episode updates in GP history PDFs ([#3436](https://github.com/damacus/med-tracker/issues/3436)) ([3006a0c](https://github.com/damacus/med-tracker/commit/3006a0cbd3d745d7db9894ba374fe21488a874d5))
* **web:** track private referrals in Health ([#3393](https://github.com/damacus/med-tracker/issues/3393)) ([ec125ba](https://github.com/damacus/med-tracker/commit/ec125ba47280102f4424d9c5fc7289867d21f5e9))


### Bug Fixes

* **ci:** reassemble and verify the pinned Playwright driver ([#3428](https://github.com/damacus/med-tracker/issues/3428)) ([dc322dd](https://github.com/damacus/med-tracker/commit/dc322ddfb8a924364e45904a8985efb6ffe89adf))
* **deps:** update dependency androidx.activity:activity-compose to v1.13.1 ([#3420](https://github.com/damacus/med-tracker/issues/3420)) ([22d178b](https://github.com/damacus/med-tracker/commit/22d178bc9a47480abafa251be395f72f4bc43fc0))
* **deps:** update dependency androidx.core:core-ktx to v1.20.0 ([#3421](https://github.com/damacus/med-tracker/issues/3421)) ([a0a7868](https://github.com/damacus/med-tracker/commit/a0a7868b2a5cd6a1bbbe36ae77695cc715f1e77d))
* **deps:** update dependency mermaid to v13 ([#3424](https://github.com/damacus/med-tracker/issues/3424)) ([db10bf8](https://github.com/damacus/med-tracker/commit/db10bf86f7d8ca7b47c49683bbbc001031dca6c7))
* **deps:** update rust crate cedar-policy to v4.16.0 ([#3422](https://github.com/damacus/med-tracker/issues/3422)) ([05c58ac](https://github.com/damacus/med-tracker/commit/05c58acc38390dce488f8ffd6bc43effe65a52fc))
* **deps:** update rust crate zip to v9.10.0 ([#3423](https://github.com/damacus/med-tracker/issues/3423)) ([95afbc2](https://github.com/damacus/med-tracker/commit/95afbc2a25351320c95c6d22a9ccd5594c0b38be))
* focus save after accepting review version ([#3450](https://github.com/damacus/med-tracker/issues/3450)) ([8e44f58](https://github.com/damacus/med-tracker/commit/8e44f58357e4f4e4fddb78f14911978998793257))
* focus the episode edit error summary ([#3452](https://github.com/damacus/med-tracker/issues/3452)) ([d02ebc4](https://github.com/damacus/med-tracker/commit/d02ebc4a0e42b65a61032cd507d1d2f464ca7f41))
* gate Renovate automerge on age and CI ([#3368](https://github.com/damacus/med-tracker/issues/3368)) ([1c5ae92](https://github.com/damacus/med-tracker/commit/1c5ae925971ad101df5b8e51c5be2bb8c7860d61))
* keep reminders on medication schedules ([#3392](https://github.com/damacus/med-tracker/issues/3392)) ([5ad48f0](https://github.com/damacus/med-tracker/commit/5ad48f0185fdec1e078708bf3bc8824145bf34f7))
* let users retry a failed medicine edit ([#3445](https://github.com/damacus/med-tracker/issues/3445)) ([9b3f203](https://github.com/damacus/med-tracker/commit/9b3f203f8568212b9aca351e7a809b4f9a33603a))
* offer retry when global search times out ([#3451](https://github.com/damacus/med-tracker/issues/3451)) ([c7215b2](https://github.com/damacus/med-tracker/commit/c7215b21d9a2fece48395f5b7e938841d0cd6d4f))
* preserve browser shortcuts in person picker ([#3449](https://github.com/damacus/med-tracker/issues/3449)) ([ec42d6a](https://github.com/damacus/med-tracker/commit/ec42d6aaff509583a7fa65c6d4170f84d2b3cf43))
* prioritise as-needed doses from episode dates ([#3429](https://github.com/damacus/med-tracker/issues/3429)) ([1235528](https://github.com/damacus/med-tracker/commit/123552844959226eeed7da4c5721d363ad3aaf83))
* **profile:** keep notification errors visible ([#3395](https://github.com/damacus/med-tracker/issues/3395)) ([fecae3b](https://github.com/damacus/med-tracker/commit/fecae3b43c2ed2ad8e1b5cc1a6509b8815e2b661))
* reject corrupt stock removal history without changing stock ([#3426](https://github.com/damacus/med-tracker/issues/3426)) ([28e8172](https://github.com/damacus/med-tracker/commit/28e8172a9bc2ff8e8f43e2f7560196350068676a))
* **reports:** keep private recaps out of printouts ([#3415](https://github.com/damacus/med-tracker/issues/3415)) ([59ba897](https://github.com/damacus/med-tracker/commit/59ba8975978e4fe78cfa13d472b8d40302383c4b))
* **reports:** preserve episode measurements and labelled outcomes in GP PDFs ([#3438](https://github.com/damacus/med-tracker/issues/3438)) ([f970164](https://github.com/damacus/med-tracker/commit/f970164b3fa59d2fd4b96bf2345ff8387a4f65e5))
* **reports:** show matching episode titles and actions once in GP history ([#3441](https://github.com/damacus/med-tracker/issues/3441)) ([9413c34](https://github.com/damacus/med-tracker/commit/9413c34d25603952e3016b6029f4ec44e8f76feb))
* **reports:** show recorded care actions and omit empty GP sections ([#3439](https://github.com/damacus/med-tracker/issues/3439)) ([9425159](https://github.com/damacus/med-tracker/commit/942515971390435a06a5dda1763b61cfff9a35ce))
* show product strength in dose stock choices ([#3427](https://github.com/damacus/med-tracker/issues/3427)) ([7c15a51](https://github.com/damacus/med-tracker/commit/7c15a51c498202a62adc3d374cffdc37b0007bde))


### Performance Improvements

* reduce database reads on signed-in pages ([#3464](https://github.com/damacus/med-tracker/issues/3464)) ([52eda3e](https://github.com/damacus/med-tracker/commit/52eda3e0b7f3df68856fb418cc8985f3a139ded1))
* reduce signed-in episode database reads ([#3467](https://github.com/damacus/med-tracker/issues/3467)) ([cb3df44](https://github.com/damacus/med-tracker/commit/cb3df44b349937b1b6aff396aeb1f916d4dfda23))
* reuse cached locale translations ([#3455](https://github.com/damacus/med-tracker/issues/3455)) ([322f3ad](https://github.com/damacus/med-tracker/commit/322f3ad1aef608fbea4ca1d04de61e0607b7b90a))
* streamline dose page rendering ([#3463](https://github.com/damacus/med-tracker/issues/3463)) ([cfe3544](https://github.com/damacus/med-tracker/commit/cfe35442f91a5d9bc6d5d4dbdc6f7676bba1769a))
* **web:** scope administration scripts ([#3461](https://github.com/damacus/med-tracker/issues/3461)) ([e0442aa](https://github.com/damacus/med-tracker/commit/e0442aa1ca88e251a0029325ec4470fac0de5e27))

## [0.6.18](https://github.com/damacus/med-tracker/compare/v0.6.17...v0.6.18) (2026-12-19)


### Features

* add Health breadcrumbs to Care history ([#3384](https://github.com/damacus/med-tracker/issues/3384)) ([384ed39](https://github.com/damacus/med-tracker/commit/384ed39ca18a59912f1311f2c02403b91bd90753))
* add private referral API ([#3376](https://github.com/damacus/med-tracker/issues/3376)) ([41c9014](https://github.com/damacus/med-tracker/commit/41c9014c26a03883bd89c41396072e7b484ecce3))
* deliver standalone health measurements ([#3380](https://github.com/damacus/med-tracker/issues/3380)) ([bf167fc](https://github.com/damacus/med-tracker/commit/bf167fc26eb76ec4e1127afbe3d6325d070282bb))
* **health:** add a personal health timeline ([#3375](https://github.com/damacus/med-tracker/issues/3375)) ([c7b48e2](https://github.com/damacus/med-tracker/commit/c7b48e274db28a734b2acf68ffe1f83ae0bc9ff6))
* invite the first owner of a household ([#3389](https://github.com/damacus/med-tracker/issues/3389)) ([0687289](https://github.com/damacus/med-tracker/commit/0687289ad079be2d9af861a56027487d1d1a99e4))
* make Health a primary destination with person selection ([deec0ce](https://github.com/damacus/med-tracker/commit/deec0cef9361d49d3647c0d8aaa0af40a1839bb3))
* record episodes, visits and conditions ([#3372](https://github.com/damacus/med-tracker/issues/3372)) ([d6b8277](https://github.com/damacus/med-tracker/commit/d6b827755c7ffeed27052197a815dbefa453997f))
* **web:** use DaisyUI breadcrumbs ([#3387](https://github.com/damacus/med-tracker/issues/3387)) ([5e4f3fc](https://github.com/damacus/med-tracker/commit/5e4f3fc430755dd81935685393f5a8912561287b))


### Bug Fixes

* **deps:** update tokio-tracing monorepo ([#3370](https://github.com/damacus/med-tracker/issues/3370)) ([19d38fd](https://github.com/damacus/med-tracker/commit/19d38fdafb1ffef66e5c532607b62cae5035fd3a))
* preserve legacy weight observation dates ([#3383](https://github.com/damacus/med-tracker/issues/3383)) ([959c71d](https://github.com/damacus/med-tracker/commit/959c71dcc7d2d942cdafa9f300e305e93ced5620))
* **reports:** use the care calendar for GP downloads ([82f42e8](https://github.com/damacus/med-tracker/commit/82f42e8bdd694bc9b648e297294c9396cad07473))


### Performance Improvements

* speed up dashboard dose recording ([#3382](https://github.com/damacus/med-tracker/issues/3382)) ([909b22f](https://github.com/damacus/med-tracker/commit/909b22fe4fec22d597269d88963dda7417fd43c7))

## [0.6.17](https://github.com/damacus/med-tracker/compare/v0.6.16...v0.6.17) (2026-12-16)


### Features

* **android:** show and record weight trends ([#3361](https://github.com/damacus/med-tracker/issues/3361)) ([84c035d](https://github.com/damacus/med-tracker/commit/84c035da1f46d044841695d0c573af4b1411abb9))
* **health:** add dated updates to episode timelines ([#3366](https://github.com/damacus/med-tracker/issues/3366)) ([5c13ef6](https://github.com/damacus/med-tracker/commit/5c13ef6436c306fe8cf66a89e282c7a66eaf33b1))
* **health:** find dated episode updates in event history ([#3367](https://github.com/damacus/med-tracker/issues/3367)) ([ad8101d](https://github.com/damacus/med-tracker/commit/ad8101d48f9b7f4ed3ef99d4adc6b6f77b470580))
* **health:** open and end episodes from event history ([#3364](https://github.com/damacus/med-tracker/issues/3364)) ([90ad480](https://github.com/damacus/med-tracker/commit/90ad4801afaf05334b2a0e3ad4039abd1e79605d))
* send opt-in weekly recaps ([#3363](https://github.com/damacus/med-tracker/issues/3363)) ([c6f4dba](https://github.com/damacus/med-tracker/commit/c6f4dba9473cf1a501106c45e7622ff849419dc1))

## [0.6.16](https://github.com/damacus/med-tracker/compare/v0.6.15...v0.6.16) (2026-12-15)


### Features

* **api:** calculate household weight trends ([#3357](https://github.com/damacus/med-tracker/issues/3357)) ([6e83cef](https://github.com/damacus/med-tracker/commit/6e83cefe5ba7166bc65e6723750c3fb7dc21a9aa))
* **avatars:** assign persistent person avatars ([#3346](https://github.com/damacus/med-tracker/issues/3346)) ([8f8511e](https://github.com/damacus/med-tracker/commit/8f8511e6a09f55a2ba56f06d69af360fc16d1208))
* **avatars:** let guardians choose dependent avatars ([#3349](https://github.com/damacus/med-tracker/issues/3349)) ([fa06cba](https://github.com/damacus/med-tracker/commit/fa06cba3bfe523de5deab7252ce2afda44bb7178))
* **avatars:** let people choose their own avatar ([#3348](https://github.com/damacus/med-tracker/issues/3348)) ([05406ee](https://github.com/damacus/med-tracker/commit/05406ee9879d12fc1fb4f86f9f00c6c1b6c7c3e3))
* **dashboard:** switch people in place and improve selector accessibility ([#3342](https://github.com/damacus/med-tracker/issues/3342)) ([6c2e31d](https://github.com/damacus/med-tracker/commit/6c2e31de5fe11c67837cb0ed84f3e27da5268c29))
* **health:** search and filter event history ([#3353](https://github.com/damacus/med-tracker/issues/3353)) ([75d7262](https://github.com/damacus/med-tracker/commit/75d7262ae2a829b2b2d3131638728f292acbb518))
* **health:** show recent events with localised dates and links to history ([#3351](https://github.com/damacus/med-tracker/issues/3351)) ([105e3a0](https://github.com/damacus/med-tracker/commit/105e3a051f58264aae705afaca43155cbc7dd69f))
* record and sync manual weight readings ([#3356](https://github.com/damacus/med-tracker/issues/3356)) ([bd8a72b](https://github.com/damacus/med-tracker/commit/bd8a72b32b37601e7ff19442f793145f60962f95))
* **reports:** offer weekly weight in GP PDFs ([#3359](https://github.com/damacus/med-tracker/issues/3359)) ([bebd68c](https://github.com/damacus/med-tracker/commit/bebd68c4572cca9a4bc362009a62bc24b582ba17))
* **reports:** switch people in place ([6b733bc](https://github.com/damacus/med-tracker/commit/6b733bca45a273afff27fb476dabbeb64d611bff))
* show live NHS dm+d import progress ([#3350](https://github.com/damacus/med-tracker/issues/3350)) ([c86ecd8](https://github.com/damacus/med-tracker/commit/c86ecd85c6a966b931f5a20b57b470019b813075))
* **web:** show private weight trends ([#3358](https://github.com/damacus/med-tracker/issues/3358)) ([8670d7e](https://github.com/damacus/med-tracker/commit/8670d7eb12f72dcddb8c123da0c145cc23c6a41b))


### Bug Fixes

* **dashboard:** clarify timeline outcomes ([#3347](https://github.com/damacus/med-tracker/issues/3347)) ([3f3f7bd](https://github.com/damacus/med-tracker/commit/3f3f7bd0c7762df2a676a5745ac9eb865b7600ca))
* refresh sign-in household chooser ([#3345](https://github.com/damacus/med-tracker/issues/3345)) ([869b278](https://github.com/damacus/med-tracker/commit/869b2780208a1072523817255c3537d898689346))
* **web:** align buttons with their actions ([#3354](https://github.com/damacus/med-tracker/issues/3354)) ([e57c263](https://github.com/damacus/med-tracker/commit/e57c2630ec31792767275dd5ee35871a556181cc))

## [0.6.15](https://github.com/damacus/med-tracker/compare/v0.6.14...v0.6.15) (2026-12-12)


### Features

* **dashboard:** add keyboard jump to the mobile next dose ([#3318](https://github.com/damacus/med-tracker/issues/3318)) ([1358ac1](https://github.com/damacus/med-tracker/commit/1358ac100307001ec0b6d94d77b51947ff3c67ea))
* share one product wordmark across web, Android and Wear OS ([#3321](https://github.com/damacus/med-tracker/issues/3321)) ([a98e1f3](https://github.com/damacus/med-tracker/commit/a98e1f35797ee0a9198ff2e0f40f4586dfe8835d))
* simplify daily medication schedules ([#3275](https://github.com/damacus/med-tracker/issues/3275)) ([190d4ff](https://github.com/damacus/med-tracker/commit/190d4ff0aa67e9dac1b6e2987dddd618c0ac825b))
* simplify dose cards and settings navigation ([#3319](https://github.com/damacus/med-tracker/issues/3319)) ([e9348c3](https://github.com/damacus/med-tracker/commit/e9348c3252ddeaea0eef8f3d7dd885944268badc))


### Bug Fixes

* **android:** recover and serialise offline doses ([#3303](https://github.com/damacus/med-tracker/issues/3303)) ([88281ef](https://github.com/damacus/med-tracker/commit/88281ef945acb35b1da55c47cff8a64607a2d15a))
* **android:** support review leases and explicit review date clears ([#3315](https://github.com/damacus/med-tracker/issues/3315)) ([9ae2764](https://github.com/damacus/med-tracker/commit/9ae2764b8d96a449dc7a9a1cb0b83d1cca45d050))
* **ci:** install current Rust verification tools ([#3309](https://github.com/damacus/med-tracker/issues/3309)) ([507bb0a](https://github.com/damacus/med-tracker/commit/507bb0a1c79e5103e7ad6fa8559d7fa98d73768f))
* **ci:** lock client tool release builds ([#3323](https://github.com/damacus/med-tracker/issues/3323)) ([4ad122d](https://github.com/damacus/med-tracker/commit/4ad122dc9a2522d368c175a63708772e2bab24d0))
* **ci:** verify the Nextest 0.9.152 binary ([#3308](https://github.com/damacus/med-tracker/issues/3308)) ([123d9d8](https://github.com/damacus/med-tracker/commit/123d9d84fa71291c6e7858f87060ae330cf5fb35))
* **clients:** retain request and credential context ([#3304](https://github.com/damacus/med-tracker/issues/3304)) ([be9a915](https://github.com/damacus/med-tracker/commit/be9a915fe1ddcc32e4b5aa660ea6ef61a89c3fd7))
* **deps:** update dependency [@awesome](https://github.com/awesome).me/webawesome to v3.16.0 ([#3311](https://github.com/damacus/med-tracker/issues/3311)) ([c26b2cb](https://github.com/damacus/med-tracker/commit/c26b2cb58d5e8107e64e027542b8f38bb8f21e8e))
* **deps:** update dependency androidx.compose:compose-bom to v2026.12.00 ([#3272](https://github.com/damacus/med-tracker/issues/3272)) ([78e7456](https://github.com/damacus/med-tracker/commit/78e7456d168e8b7356c778889d2a68c97a6c14b3))
* **deps:** update rust crate getrandom to v0.4.4 ([#3289](https://github.com/damacus/med-tracker/issues/3289)) ([3461f39](https://github.com/damacus/med-tracker/commit/3461f39a6f9d636c83024a07f336fa4baa1366d4))
* **deps:** update rust crate sghtmltopdf to v0.8.1 ([#3286](https://github.com/damacus/med-tracker/issues/3286)) ([cbc3ba9](https://github.com/damacus/med-tracker/commit/cbc3ba9a5f04fb32e97427abde563a8f9e430e70))
* **dev:** activate Serena for Rust in each MedTracker worktree ([#3293](https://github.com/damacus/med-tracker/issues/3293)) ([d446f7d](https://github.com/damacus/med-tracker/commit/d446f7d9e7e1ad0b4b16581d719da3d3f238df4a))
* **doses:** show unsaved amounts on stale forms ([#3324](https://github.com/damacus/med-tracker/issues/3324)) ([a278d07](https://github.com/damacus/med-tracker/commit/a278d07bd988807d35a3dbeba7b642630b41ca17))
* improve keyboard access to medication flows ([e7ec779](https://github.com/damacus/med-tracker/commit/e7ec779f2e3ee27d1726e3bf20f0ee6ae7e4ffb9))
* preserve dose, history and export state ([#3302](https://github.com/damacus/med-tracker/issues/3302)) ([b75b42b](https://github.com/damacus/med-tracker/commit/b75b42b3603cc760977033db546bbf740f5aebbe))
* preserve named dose slot behavior across scheduling and backups ([3e7a19f](https://github.com/damacus/med-tracker/commit/3e7a19fb3c4af41da46f6e8efb451e5a29c60848))
* **profile:** explain ZIP archive restore limits ([#3317](https://github.com/damacus/med-tracker/issues/3317)) ([04891ab](https://github.com/damacus/med-tracker/commit/04891aba0138ae97c5b6b2555cf740ae6573e7eb))
* retain dosage choice for dashboard stock ([#3294](https://github.com/damacus/med-tracker/issues/3294)) ([374adac](https://github.com/damacus/med-tracker/commit/374adac6fe362a3fc27f1de19e356af6dbf246ce))
* score dose timing against revised schedules ([#3295](https://github.com/damacus/med-tracker/issues/3295)) ([319e4b6](https://github.com/damacus/med-tracker/commit/319e4b6428fb3f707ccad2f0d20f76fe8e5021f3))
* **tooling:** validate generated Kotlin Gradle settings ([#3314](https://github.com/damacus/med-tracker/issues/3314)) ([ddef9d1](https://github.com/damacus/med-tracker/commit/ddef9d108c76b2443902d3f54b3f43a44bc748d4))


### Performance Improvements

* **doses:** limit history to timing windows ([#3326](https://github.com/damacus/med-tracker/issues/3326)) ([31b4eaf](https://github.com/damacus/med-tracker/commit/31b4eafa345856fde9a77063e470431172ae8eae))

## [0.6.14](https://github.com/damacus/med-tracker/compare/v0.6.13...v0.6.14) (2026-12-04)


### Features

* preserve personal care history ([#3247](https://github.com/damacus/med-tracker/issues/3247)) ([ec80722](https://github.com/damacus/med-tracker/commit/ec80722ae60adf6ca5f090e9441f264d483838a4)), closes [#3236](https://github.com/damacus/med-tracker/issues/3236)


### Bug Fixes

* **ci:** allow Rust image patch drift ([cbd882c](https://github.com/damacus/med-tracker/commit/cbd882c0bcfd979f61dc26676d60ea980e8dd9bf))
* **deps:** update daisyui to v5.8.3 ([2d8f156](https://github.com/damacus/med-tracker/commit/2d8f156f7be0708282e16e020df68e42bea2ed76))
* **deps:** update dependency mermaid to v12.4.1 ([#3268](https://github.com/damacus/med-tracker/issues/3268)) ([8f169e3](https://github.com/damacus/med-tracker/commit/8f169e3bbda0ac8d54a10c799e861dfb1cdf07bd))
* **deps:** update mermaid to v12.4.0 ([ebddb69](https://github.com/damacus/med-tracker/commit/ebddb69ba67b5ebec2ebeb8cbfa662cb2d0460cb))
* **deps:** update rust crate clap to v4.6.10 ([#3221](https://github.com/damacus/med-tracker/issues/3221)) ([c3e36d0](https://github.com/damacus/med-tracker/commit/c3e36d0f7075448211e85da1b2690fdcf4180c82))
* **deps:** update rust crate loco-rs to v1.4.0 ([#3259](https://github.com/damacus/med-tracker/issues/3259)) ([2b8c1d4](https://github.com/damacus/med-tracker/commit/2b8c1d42b2af065e49bb368b4e5137116ad682d4))
* **deps:** update rust crate zip to v9.9.0 ([2037e02](https://github.com/damacus/med-tracker/commit/2037e02780ed07fa348ca5b1dc8487079d5b79c7))
* match stock to saved prescriptions ([#3269](https://github.com/damacus/med-tracker/issues/3269)) ([dd42a12](https://github.com/damacus/med-tracker/commit/dd42a123734e3047a527da6033186bb1f88961ba))
* restrict app token issuance ([7f7d11f](https://github.com/damacus/med-tracker/commit/7f7d11f065816bc2ee1e8c938cd6cd89117fae70))

## [0.6.13](https://github.com/damacus/med-tracker/compare/v0.6.12...v0.6.13) (2026-11-26)


### Features

* **android:** enable local dev OIDC login and close phone app gaps ([#3206](https://github.com/damacus/med-tracker/issues/3206)) ([23f4a41](https://github.com/damacus/med-tracker/commit/23f4a41e326b82e073060366488324f03cd8a2d4))


### Bug Fixes

* **auth:** support sign-in without a notification API ([#3214](https://github.com/damacus/med-tracker/issues/3214)) ([3ab5d6b](https://github.com/damacus/med-tracker/commit/3ab5d6b35ca30b1375d1dd82768e2178a74f4cf3))

## [0.6.12](https://github.com/damacus/med-tracker/compare/v0.6.11...v0.6.12) (2026-11-26)


### Features

* reserve household stock for a person ([#3196](https://github.com/damacus/med-tracker/issues/3196)) ([e6d8caa](https://github.com/damacus/med-tracker/commit/e6d8caa6f638c3cc6019ea3c7b45a3d115efa0ee))


### Bug Fixes

* apply the role offered on reinvitation ([#3203](https://github.com/damacus/med-tracker/issues/3203)) ([651c701](https://github.com/damacus/med-tracker/commit/651c70147230b2a0e3510ceaa78d90260efed38b))
* **deps:** update rust crate zip to v9.8.2 ([#3205](https://github.com/damacus/med-tracker/issues/3205)) ([7b2e799](https://github.com/damacus/med-tracker/commit/7b2e799253289d3cd522f5fb25f879231720256b))
* enforce spacing for backdated doses ([#3201](https://github.com/damacus/med-tracker/issues/3201)) ([49df2b2](https://github.com/damacus/med-tracker/commit/49df2b2b2ca8434aaabe224a5679859adfe9096f))
* index portable import references ([#3202](https://github.com/damacus/med-tracker/issues/3202)) ([b115d0c](https://github.com/damacus/med-tracker/commit/b115d0cd9464c9cd8a18949a837d825d564b3678))
* limit work when projecting dose timelines ([#3204](https://github.com/damacus/med-tracker/issues/3204)) ([788b51e](https://github.com/damacus/med-tracker/commit/788b51e87b5e07bf824a1a6643e42920b2ae32c4))
* polish account security settings ([#3207](https://github.com/damacus/med-tracker/issues/3207)) ([1397e40](https://github.com/damacus/med-tracker/commit/1397e409c94be4a8dea47abcc9d85a3a114b2048))
* resolve Open Food Facts barcodes ([#3211](https://github.com/damacus/med-tracker/issues/3211)) ([e4a9f04](https://github.com/damacus/med-tracker/commit/e4a9f049cdf37a60b783c8cecb85dbb0918db886))
* retire person location memberships ([#3195](https://github.com/damacus/med-tracker/issues/3195)) ([178acbc](https://github.com/damacus/med-tracker/commit/178acbc829a24f7470ff512a877e6c1d770c3984))

## [0.6.11](https://github.com/damacus/med-tracker/compare/v0.6.10...v0.6.11) (2026-11-23)


### Features

* queue encrypted household exports ([#3158](https://github.com/damacus/med-tracker/issues/3158)) ([c5b06f5](https://github.com/damacus/med-tracker/commit/c5b06f5938df43c884ec5c84bb6fff19acf1de8c))
* unify Profile and Administration ([#3156](https://github.com/damacus/med-tracker/issues/3156)) ([9d8c982](https://github.com/damacus/med-tracker/commit/9d8c982ae89cfd00a57e04e55446871a170a4aa6))


### Bug Fixes

* **android:** compile against SDK 37.1 ([#3192](https://github.com/damacus/med-tracker/issues/3192)) ([70e668e](https://github.com/damacus/med-tracker/commit/70e668e0479327c503a5799c29d49a78fa020eaa))
* correct medication stock forecasts ([#3157](https://github.com/damacus/med-tracker/issues/3157)) ([2ae9454](https://github.com/damacus/med-tracker/commit/2ae94544c33a3836b88c25c9057a19965cce2399))
* **deps:** update dependency androidx.compose:compose-bom to v2026.11.01 ([#3185](https://github.com/damacus/med-tracker/issues/3185)) ([e115c6e](https://github.com/damacus/med-tracker/commit/e115c6e0065788d3ec46eb45bca734ead6095b7c))
* **deps:** update lifecycle to v2.11.1 ([#3178](https://github.com/damacus/med-tracker/issues/3178)) ([525a193](https://github.com/damacus/med-tracker/commit/525a193ec700ca8c85ca7d11bb37e780aa6a0e14))
* **deps:** update navigation3 to v1.2.2 ([#3179](https://github.com/damacus/med-tracker/issues/3179)) ([6be7865](https://github.com/damacus/med-tracker/commit/6be7865b10615a80caa9b4ee907ba1a93935320a))
* **deps:** update rust crate bytes to v1.12.2 ([#3163](https://github.com/damacus/med-tracker/issues/3163)) ([95e0c21](https://github.com/damacus/med-tracker/commit/95e0c217f60c858ab29a27d36dd087e68da7b3a8))
* **deps:** update rust crate clap to v4.6.9 ([#3180](https://github.com/damacus/med-tracker/issues/3180)) ([61fec37](https://github.com/damacus/med-tracker/commit/61fec37f7fccd664fd7b6a122e9668fae25eb53e))
* **deps:** update rust crate regex to v1.13.2 ([#3167](https://github.com/damacus/med-tracker/issues/3167)) ([df83bb8](https://github.com/damacus/med-tracker/commit/df83bb81b8912d190d76542c24b008778bbe6df5))
* **deps:** update rust crate url to v2.5.9 ([#3181](https://github.com/damacus/med-tracker/issues/3181)) ([8eca038](https://github.com/damacus/med-tracker/commit/8eca0382d770247b95225ee07437b76743f95b18))
* **deps:** update rust crate zip to v9.7.3 ([#3164](https://github.com/damacus/med-tracker/issues/3164)) ([5c08f92](https://github.com/damacus/med-tracker/commit/5c08f92c00c3d9cd4f4a1d9e4c9267e7437f32da))
* **deps:** update rust crate zip to v9.8.1 ([#3186](https://github.com/damacus/med-tracker/issues/3186)) ([2220616](https://github.com/damacus/med-tracker/commit/222061626a4a26602de4ac2c96781b4072c4c6a4))
* **deps:** update wearcompose to v1.7.2 ([#3182](https://github.com/damacus/med-tracker/issues/3182)) ([d2bb568](https://github.com/damacus/med-tracker/commit/d2bb5688d9a05c78ad6d0251e292075963d5174d))
* enable system admin dm+d access ([#3154](https://github.com/damacus/med-tracker/issues/3154)) ([29c3ff3](https://github.com/damacus/med-tracker/commit/29c3ff3e84b16b2c770195589acd059369577046))
* improve administration navigation ([#3168](https://github.com/damacus/med-tracker/issues/3168)) ([260ba82](https://github.com/damacus/med-tracker/commit/260ba824854d090663688e60df9d2cbdb497d988))
* preserve care database diagnostics ([#3160](https://github.com/damacus/med-tracker/issues/3160)) ([e1728e5](https://github.com/damacus/med-tracker/commit/e1728e5c051fba0980f42c05ce533847fa79ba05))
* retain transitive advisory checks ([#3191](https://github.com/damacus/med-tracker/issues/3191)) ([63acae6](https://github.com/damacus/med-tracker/commit/63acae6bd0ed49d6bf48052adcad515832e2cd70))
* use the published release image ([#3190](https://github.com/damacus/med-tracker/issues/3190)) ([de2a06d](https://github.com/damacus/med-tracker/commit/de2a06d78eaa819ce1d57e0f2969c089595d6764))
* use the schedule zone for taper limits ([#3161](https://github.com/damacus/med-tracker/issues/3161)) ([0ebd1ee](https://github.com/damacus/med-tracker/commit/0ebd1ee41d7e0e9ad2144c99a391e3c746b7e2d0))


### Performance Improvements

* avoid duplicate inventory reads ([#3189](https://github.com/damacus/med-tracker/issues/3189)) ([7433e36](https://github.com/damacus/med-tracker/commit/7433e365b834f93dc34dd1c1328f88faf066c6f0))
* cache embedded translation maps ([#3162](https://github.com/damacus/med-tracker/issues/3162)) ([2edfaff](https://github.com/damacus/med-tracker/commit/2edfaff163735b51b45096414b3ed3d28eb33208))
* limit dashboard dose history reads ([#3165](https://github.com/damacus/med-tracker/issues/3165)) ([efde79f](https://github.com/damacus/med-tracker/commit/efde79f96feb83eff27b23dcdfe091b1eeeced94))

## [0.6.10](https://github.com/damacus/med-tracker/compare/v0.6.9...v0.6.10) (2026-11-17)


### Bug Fixes

* **ci:** identify release repository ([#3151](https://github.com/damacus/med-tracker/issues/3151)) ([dff5869](https://github.com/damacus/med-tracker/commit/dff5869e715ec02cafec92e550a9e7409cb8e851))

## [0.6.9](https://github.com/damacus/med-tracker/compare/v0.6.8...v0.6.9) (2026-11-17)


### Features

* **ui:** unify dashboard and medication management ([#3149](https://github.com/damacus/med-tracker/issues/3149)) ([1d28494](https://github.com/damacus/med-tracker/commit/1d28494c2b2a7e9f2b18ebaef62e7bdbea04e7be))


### Bug Fixes

* **deps:** update rust crate cedar-policy to v4.15.0 ([#3139](https://github.com/damacus/med-tracker/issues/3139)) ([6cc3e7e](https://github.com/damacus/med-tracker/commit/6cc3e7e31decfc6359495f7ab6b9cb875ea85770))
* **deps:** update rust crate clap to v4.6.8 ([#3143](https://github.com/damacus/med-tracker/issues/3143)) ([5764ba5](https://github.com/damacus/med-tracker/commit/5764ba5a35a1afd135ae69f852df3599e8806566))
* **deps:** update rust crate zip to v9.6.1 ([#3137](https://github.com/damacus/med-tracker/issues/3137)) ([9a381d9](https://github.com/damacus/med-tracker/commit/9a381d9981330955bbdfd5e677252dbda63eaf14))
* publish releases after images ([#3148](https://github.com/damacus/med-tracker/issues/3148)) ([c35a339](https://github.com/damacus/med-tracker/commit/c35a33998fc7a59e50dc563eebb6231fc74f6a6f))
* restore production image name ([#3140](https://github.com/damacus/med-tracker/issues/3140)) ([f0095bb](https://github.com/damacus/med-tracker/commit/f0095bb0e247f79a240f3e249984001c6c298869))
* wait before auto-merging updates ([#3146](https://github.com/damacus/med-tracker/issues/3146)) ([75c4c4a](https://github.com/damacus/med-tracker/commit/75c4c4a0c6846ad085d339180bdc2245ceacc8e8))

## [0.6.8](https://github.com/damacus/med-tracker/compare/v0.6.7...v0.6.8) (2026-11-16)


### Features

* move medicines between storage locations ([#3133](https://github.com/damacus/med-tracker/issues/3133)) ([9046359](https://github.com/damacus/med-tracker/commit/90463593265c3560f9d33087c7c4f5c689f287d1))


### Bug Fixes

* **deps:** update rust crate sghtmltopdf to v0.8.0 ([#3128](https://github.com/damacus/med-tracker/issues/3128)) ([2b7a391](https://github.com/damacus/med-tracker/commit/2b7a391be95bfc2bb20aebeb3b6dacf61c1a55a5))
* **deps:** update rust crate zip to v9.6.0 ([#3129](https://github.com/damacus/med-tracker/issues/3129)) ([12532a7](https://github.com/damacus/med-tracker/commit/12532a7113e4f68dcf5d3e334f917c8e3ae43af1))
* record actual and historical doses ([#3122](https://github.com/damacus/med-tracker/issues/3122)) ([4681b51](https://github.com/damacus/med-tracker/commit/4681b514225086f94555472e31c6bf71ed0de101))
* restore standalone PWA installation ([#3131](https://github.com/damacus/med-tracker/issues/3131)) ([73141b3](https://github.com/damacus/med-tracker/commit/73141b3e88cf0e81dde0f9865114b265615c9ecf))
* show terminal guardian relationship status ([#3118](https://github.com/damacus/med-tracker/issues/3118)) ([e9d7f41](https://github.com/damacus/med-tracker/commit/e9d7f41eb6fdf70d0ae7412094f9ad19ee9e4f93))
* use sign-in layout for password reset ([#3119](https://github.com/damacus/med-tracker/issues/3119)) ([447771c](https://github.com/damacus/med-tracker/commit/447771cf2ac6ef14c864a43df7288fe136626e6d))

## [0.6.7](https://github.com/damacus/med-tracker/compare/v0.6.6...v0.6.7) (2026-11-14)


### Bug Fixes

* keep password reset submission feedback ([#3117](https://github.com/damacus/med-tracker/issues/3117)) ([2853f97](https://github.com/damacus/med-tracker/commit/2853f97bf015b3cb039f473d538cfd6d03230f0d))
* unblock password reset requests ([#3115](https://github.com/damacus/med-tracker/issues/3115)) ([ded656b](https://github.com/damacus/med-tracker/commit/ded656b37e374fd74a4e554097a42bced85d0e20))

## [0.6.6](https://github.com/damacus/med-tracker/compare/v0.6.5...v0.6.6) (2026-11-13)


### Bug Fixes

* **auth:** correct Zitadel sign-in flow ([#3110](https://github.com/damacus/med-tracker/issues/3110)) ([82fdf50](https://github.com/damacus/med-tracker/commit/82fdf5030754f6d8c321d55f4c226573ea2aafcd))
* **auth:** restore registration and browser sign-in ([#3107](https://github.com/damacus/med-tracker/issues/3107)) ([f06417c](https://github.com/damacus/med-tracker/commit/f06417c156429a995f66102c0c32d211e434313f))
* restore account menu sign out ([#3112](https://github.com/damacus/med-tracker/issues/3112)) ([f6bb095](https://github.com/damacus/med-tracker/commit/f6bb0956f6aeb7537ccbef2c4da7415811cc0777))

## [0.6.5](https://github.com/damacus/med-tracker/compare/v0.6.4...v0.6.5) (2026-11-12)


### Features

* **config:** accept PostgreSQL connection fields ([#3105](https://github.com/damacus/med-tracker/issues/3105)) ([a92e7af](https://github.com/damacus/med-tracker/commit/a92e7af546b6c34bb34e4a860b06af3d646a459e))

## [0.6.4](https://github.com/damacus/med-tracker/compare/v0.6.3...v0.6.4) (2026-11-12)


### Bug Fixes

* **deps:** update axum sessions ([#3100](https://github.com/damacus/med-tracker/issues/3100)) ([b183154](https://github.com/damacus/med-tracker/commit/b183154c897e1195e272c837ea308b7790b59768))
* **deps:** update dependency org.jetbrains.kotlinx:kotlinx-serialization-json to v1.13.0 ([#3097](https://github.com/damacus/med-tracker/issues/3097)) ([60ca6f9](https://github.com/damacus/med-tracker/commit/60ca6f9d15f4035d05ddebc4cfb7011a7dd02e91))
* make medicine lookup order sortable ([#3094](https://github.com/damacus/med-tracker/issues/3094)) ([31934e6](https://github.com/damacus/med-tracker/commit/31934e62a248e9f5331fea19a204d77ae803902c))
* require household AI opt-in ([#3102](https://github.com/damacus/med-tracker/issues/3102)) ([abd4fb9](https://github.com/damacus/med-tracker/commit/abd4fb9be0f2a76799d30bf8630bbef10131eb5f))
* scope medication barcodes to households ([#3091](https://github.com/damacus/med-tracker/issues/3091)) ([859575c](https://github.com/damacus/med-tracker/commit/859575cbd2a0760f0a0a9f85ce610286e0638a08))

## [0.6.3](https://github.com/damacus/med-tracker/compare/v0.6.2...v0.6.3) (2026-11-11)


### Bug Fixes

* **oauth:** require S256 PKCE for all clients ([#3092](https://github.com/damacus/med-tracker/issues/3092)) ([e6f3402](https://github.com/damacus/med-tracker/commit/e6f3402335f8b957234e01ace86d1659f980c6a6))
* respect trusted proxies in auth limits ([#3090](https://github.com/damacus/med-tracker/issues/3090)) ([f1510b7](https://github.com/damacus/med-tracker/commit/f1510b717bd198a807bc16c515e9d728e2a1e34d))

## [0.6.2](https://github.com/damacus/med-tracker/compare/v0.6.1...v0.6.2) (2026-11-11)


### Bug Fixes

* **deps:** update rust crate zip to v9.5.1 ([#3082](https://github.com/damacus/med-tracker/issues/3082)) ([9a4e31b](https://github.com/damacus/med-tracker/commit/9a4e31b529267f76c4916803dc44807e0b6e096b))
* preserve OIDC environment strings ([#3085](https://github.com/damacus/med-tracker/issues/3085)) ([52aa573](https://github.com/damacus/med-tracker/commit/52aa57311b2abe3682c882ea477572d9b802b019))
* use upstream BJW app-template ([#3087](https://github.com/damacus/med-tracker/issues/3087)) ([83a633c](https://github.com/damacus/med-tracker/commit/83a633c20e4302834d09521df46ce0c80c13d175))

## [0.6.1](https://github.com/damacus/med-tracker/compare/v0.6.0...v0.6.1) (2026-11-11)


### Bug Fixes

* restore generic OIDC configuration ([#3080](https://github.com/damacus/med-tracker/issues/3080)) ([1c0243b](https://github.com/damacus/med-tracker/commit/1c0243b5253dd1bd63ca688955afd57759bd2ee6))

## [0.6.0](https://github.com/damacus/med-tracker/compare/v0.5.35...v0.6.0) (2026-11-10)


### ⚠ BREAKING CHANGES

* archive the Rails application and decouple tests from it ([#3028](https://github.com/damacus/med-tracker/issues/3028))
* **auth:** Start the Rust application with a new empty PostgreSQL 18 database and fresh accounts. Rails passwords, passkeys, authenticator enrolments, sessions and recovery tokens are not imported. Existing Rails sessions cannot authenticate to Rust. Clinical data transfer uses portable export/import into the fresh database, separately from new Better Auth credentials. Complete Rails-export compatibility is still being verified under #2702; this is not a promise that every historical export imports unchanged. There is no Rails schema adoption, password/passkey/session/auth-record conversion or reverse migration. Keep existing installations separate; do not reset their databases or assume Rails can consume Rust-created records. There is no supported rollback from 0.6 to Rails. A full Rails export at transition does not import data into Rust. A retained Rails site holds only pre-cutover state. Preserving data written in 0.6 requires a separate Rust-side export; no Rails importer or lossless switchback is promised.

### Features

* **accounts:** add verified signup, invitation onboarding and verification resend ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* add account-owned dose history reads ([#2982](https://github.com/damacus/med-tracker/issues/2982)) ([a96f7e3](https://github.com/damacus/med-tracker/commit/a96f7e3c92fca18e75390f35d249823d7724a72c))
* add disposable Loco canary seed ([#2889](https://github.com/damacus/med-tracker/issues/2889)) ([63a08c2](https://github.com/damacus/med-tracker/commit/63a08c2f31ba350502809e8d46f06633f69005ae))
* add OpenTelemetry logs and traces to the Rust app ([#3037](https://github.com/damacus/med-tracker/issues/3037)) ([41c1e6f](https://github.com/damacus/med-tracker/commit/41c1e6fbf0ef510367615c136a4b57d06078ffb2))
* add responsive login artwork ([#2895](https://github.com/damacus/med-tracker/issues/2895)) ([230356f](https://github.com/damacus/med-tracker/commit/230356fb69ad0aebaf7d15d9236f49321aceba8a))
* **admin:** add household overview and navigation ([#2777](https://github.com/damacus/med-tracker/issues/2777)) ([41e57fb](https://github.com/damacus/med-tracker/commit/41e57fbf7686f3a3d246a44ba1c9a35279c7af97))
* **admin:** add member details and history ([#2852](https://github.com/damacus/med-tracker/issues/2852)) ([bc3a5d8](https://github.com/damacus/med-tracker/commit/bc3a5d8c879bd616f8242cf084a0bc8d820ce412))
* **admin:** browse household security audit ([#2778](https://github.com/damacus/med-tracker/issues/2778)) ([0bdab09](https://github.com/damacus/med-tracker/commit/0bdab0952f120938f083dd221cfbabda249e093a))
* **admin:** complete household member controls ([#2846](https://github.com/damacus/med-tracker/issues/2846)) ([719b9fd](https://github.com/damacus/med-tracker/commit/719b9fdb75d008d0bb56714858b58d3b1a47e58d))
* **admin:** manage member access in bulk ([#2856](https://github.com/damacus/med-tracker/issues/2856)) ([08f8e1e](https://github.com/damacus/med-tracker/commit/08f8e1e056a13de45426a7fc5293019225f93b65))
* **admin:** recover orphaned minor guardians ([#2849](https://github.com/damacus/med-tracker/issues/2849)) ([e3c2fc7](https://github.com/damacus/med-tracker/commit/e3c2fc7e231502f2c246ab259757daa0810bef99))
* **admin:** track invitation sending status ([#2854](https://github.com/damacus/med-tracker/issues/2854)) ([bc5dc13](https://github.com/damacus/med-tracker/commit/bc5dc13a66d30029fafb78d2795794e993edca70))
* allow profiles and history without households ([#2955](https://github.com/damacus/med-tracker/issues/2955)) ([234e65a](https://github.com/damacus/med-tracker/commit/234e65ac45d06742354f2ae468354dd6bafbe746))
* **api-keys:** add scoped expiring personal keys and revocation ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **api:** add getCurrentProfile household me read ([#2540](https://github.com/damacus/med-tracker/issues/2540)) ([00caaea](https://github.com/damacus/med-tracker/commit/00caaea82021b9b272ff59b3af73267f94c48371))
* **api:** add getHouseholdUiCapabilities read ([#2541](https://github.com/damacus/med-tracker/issues/2541)) ([f4ebd51](https://github.com/damacus/med-tracker/commit/f4ebd516a2c3e0644bf1fd4debdedb8c0efc6889))
* **api:** add profile and notification settings ([#2492](https://github.com/damacus/med-tracker/issues/2492)) ([2c8a476](https://github.com/damacus/med-tracker/commit/2c8a4762f46af063f5c811b3607ee9521536ac16))
* **api:** cover getDosageOption contract responses ([#2516](https://github.com/damacus/med-tracker/issues/2516)) ([e006489](https://github.com/damacus/med-tracker/commit/e0064891202acf520848488662eba8744aeadf52))
* **api:** cover getHouseholdAdminSettings contract responses ([#2517](https://github.com/damacus/med-tracker/issues/2517)) ([4ced3c8](https://github.com/damacus/med-tracker/commit/4ced3c8a3402720a30d2b855d47e4ae02240c4fc))
* **api:** cover listMemberships contract responses ([#2519](https://github.com/damacus/med-tracker/issues/2519)) ([93abddd](https://github.com/damacus/med-tracker/commit/93abdddbccf7db23ca03ed7d120e69056a44404b))
* **api:** cover listPersonMedications contract responses ([#2518](https://github.com/damacus/med-tracker/issues/2518)) ([c48f653](https://github.com/damacus/med-tracker/commit/c48f6537a06e1d3cd8d5034017ed1967ac181dde))
* **api:** cover remaining list endpoint contract responses ([#2520](https://github.com/damacus/med-tracker/issues/2520)) ([6fe3b72](https://github.com/damacus/med-tracker/commit/6fe3b7239a9e454e5b7e9fd1b99820aea7004dfa))
* **api:** expose trace IDs in errors ([#3042](https://github.com/damacus/med-tracker/issues/3042)) ([a5dde69](https://github.com/damacus/med-tracker/commit/a5dde69259b4f4fa897cd6654d812708688b7a52))
* **api:** harden OpenAPI contract assertions ([#2514](https://github.com/damacus/med-tracker/issues/2514)) ([1aead26](https://github.com/damacus/med-tracker/commit/1aead26a3bc551bd8b06238c82deb969773f24cc))
* **api:** manage account sessions and logout ([#2469](https://github.com/damacus/med-tracker/issues/2469)) ([8a9889f](https://github.com/damacus/med-tracker/commit/8a9889f5c3f62994146ca3040f0164ca7fe2a179))
* archive the Rails application and decouple tests from it ([#3028](https://github.com/damacus/med-tracker/issues/3028)) ([95a5e07](https://github.com/damacus/med-tracker/commit/95a5e0722eab755d3d953c683bf68f254f51e1ee))
* **auth:** add password and verified passkey sign-in with optional TOTP ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **auth:** complete Loco account security ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* capture invitation emails locally ([#2966](https://github.com/damacus/med-tracker/issues/2966)) ([52d4e83](https://github.com/damacus/med-tracker/commit/52d4e83047bd6511fe2051be3faabd47ed6814b2))
* **care:** add person health and carer journeys ([#2497](https://github.com/damacus/med-tracker/issues/2497)) ([b96762f](https://github.com/damacus/med-tracker/commit/b96762f474987360a7b4ceae6623f53172ab83ad))
* **care:** complete care workflows and medication reviews ([#2617](https://github.com/damacus/med-tracker/issues/2617)) ([672dbc0](https://github.com/damacus/med-tracker/commit/672dbc0d1520ee586ce625f0dbfec7fb3eba0544))
* **care:** improve medication care journeys ([#2481](https://github.com/damacus/med-tracker/issues/2481)) ([f3e7c13](https://github.com/damacus/med-tracker/commit/f3e7c1321af08683329e01a79a64735166d135b8))
* **care:** person-owned schedules and care sharing ([#2684](https://github.com/damacus/med-tracker/issues/2684), [#2976](https://github.com/damacus/med-tracker/issues/2976); fixes [#2994](https://github.com/damacus/med-tracker/issues/2994), [#2995](https://github.com/damacus/med-tracker/issues/2995)) ([#3013](https://github.com/damacus/med-tracker/issues/3013)) ([5d40772](https://github.com/damacus/med-tracker/commit/5d40772ba10527497a2045ae7073e59f92183cbe))
* **care:** sync changes and manage dose records ([#2460](https://github.com/damacus/med-tracker/issues/2460)) ([f65b52a](https://github.com/damacus/med-tracker/commit/f65b52aac76d2546a39d3c7276c106b77ec08415))
* complete household invitations ([#2785](https://github.com/damacus/med-tracker/issues/2785)) ([c92f44e](https://github.com/damacus/med-tracker/commit/c92f44ee0a25e0478276c40dbac6a7f4d790ab03))
* **dashboard:** migrate Rails care layouts ([#2505](https://github.com/damacus/med-tracker/issues/2505)) ([deb2b47](https://github.com/damacus/med-tracker/commit/deb2b47d5ef4c2b84dca5ac6785e40ddf3af4f13))
* **db:** create complete databases through Loco ([#2569](https://github.com/damacus/med-tracker/issues/2569)) ([090956d](https://github.com/damacus/med-tracker/commit/090956d87233aa7f0396530050e1bb0365022227))
* deliver dose-due reminders to managed dependants ([#2788](https://github.com/damacus/med-tracker/issues/2788)) ([62ab855](https://github.com/damacus/med-tracker/commit/62ab855049cf7c92d9ae4a48b9659581871d607e))
* **doses:** confirm scheduled dose decisions ([#2555](https://github.com/damacus/med-tracker/issues/2555)) ([f38694f](https://github.com/damacus/med-tracker/commit/f38694f8c4bd46ea771a56bf244c3835ca9d09c2))
* export application metrics ([#3039](https://github.com/damacus/med-tracker/issues/3039)) ([4417964](https://github.com/damacus/med-tracker/commit/4417964f3ab031883c940847e1592c85af45f103))
* **households:** open the active dashboard ([#2776](https://github.com/damacus/med-tracker/issues/2776)) ([dcc44cc](https://github.com/damacus/med-tracker/commit/dcc44cc81591c86fdb6f04f9047354c7508c8ac7))
* **identity:** add verified email changes and ZITADEL registration, linking and unlinking ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **identity:** reuse people across households ([#2781](https://github.com/damacus/med-tracker/issues/2781)) ([2f5d78f](https://github.com/damacus/med-tracker/commit/2f5d78f6fc8996d0a62f3fe756f7c165815c31ad))
* include declared dependants in missed-dose recipients ([#2787](https://github.com/damacus/med-tracker/issues/2787)) ([fca01e8](https://github.com/damacus/med-tracker/commit/fca01e81ed9e84ac6dd840f4a9c7b43ac1efcf33))
* **loco:** establish the migrated application baseline ([3f4a7f9](https://github.com/damacus/med-tracker/commit/3f4a7f952ef857b0f4f6e26105d9c39747771b0a))
* **nhs-dmd:** complete catalogue import parity and timing logs ([#2615](https://github.com/damacus/med-tracker/issues/2615)) ([99154e3](https://github.com/damacus/med-tracker/commit/99154e36686db793952cfc0120de4d7469079320))
* **notifications:** make browser reminders recoverable ([#2564](https://github.com/damacus/med-tracker/issues/2564)) ([35fd333](https://github.com/damacus/med-tracker/commit/35fd33355e6c9461c836a3a8dbbd025c99a77875))
* **passwords:** reject common compromised passwords using a local blocklist ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **platform:** add owner-approved support access ([#2489](https://github.com/damacus/med-tracker/issues/2489)) ([1e2184f](https://github.com/damacus/med-tracker/commit/1e2184fb4e2f753a63e254dbc5aec29cb61e7fa1))
* prepare household clinical transfers ([#2990](https://github.com/damacus/med-tracker/issues/2990)) ([f1dc161](https://github.com/damacus/med-tracker/commit/f1dc1618be3364bdf8931311d76c1bb2a66424e4))
* **profile:** add account-owned avatar API ([#2755](https://github.com/damacus/med-tracker/issues/2755)) ([29f0b49](https://github.com/damacus/med-tracker/commit/29f0b49d73950bb9470d34e56c0d4c83ff5b998d))
* **profile:** add account-owned profile API ([#2748](https://github.com/damacus/med-tracker/issues/2748)) ([5d1ec22](https://github.com/damacus/med-tracker/commit/5d1ec22b9cc16a18ae622b98d0d6cbeb1c501892))
* **profile:** add Gravatar support ([#2527](https://github.com/damacus/med-tracker/issues/2527)) ([d704965](https://github.com/damacus/med-tracker/commit/d7049656aee7c0743085df9d20d1b4514a39f393))
* **profile:** port four-tab profile to Loco ([#2504](https://github.com/damacus/med-tracker/issues/2504)) ([b50951e](https://github.com/damacus/med-tracker/commit/b50951e09323060ec7a8d6c6f08a0750db0c3b25))
* publish Loco beta images from main ([#2980](https://github.com/damacus/med-tracker/issues/2980)) ([5852697](https://github.com/damacus/med-tracker/commit/5852697b74a47bb771725848118eedc0307a9214))
* **recovery:** add acknowledged single-use recovery codes and secure email recovery ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **release:** rehearse saved-state rollback ([#2468](https://github.com/damacus/med-tracker/issues/2468)) ([01a8a93](https://github.com/damacus/med-tracker/commit/01a8a9359dcec1ddcff496a4ee4931291dee6415))
* **reports:** add health and review PDFs ([#2470](https://github.com/damacus/med-tracker/issues/2470)) ([1c3c3da](https://github.com/damacus/med-tracker/commit/1c3c3da954fb50370371fd019b924a93a547c2a7))
* **rust:** add browser health-history PDF download page ([#2388](https://github.com/damacus/med-tracker/issues/2388)) ([596cb6f](https://github.com/damacus/med-tracker/commit/596cb6f062af8232b01bddedeccd8e7a969f24d9))
* **rust:** add NHS dm+d admin import slice ([1db3993](https://github.com/damacus/med-tracker/commit/1db399334290b762f8ba6498a895ec7b30df1306))
* **scanner:** add scan and stock journeys ([#2525](https://github.com/damacus/med-tracker/issues/2525)) ([63d4f1b](https://github.com/damacus/med-tracker/commit/63d4f1bca4a52482812ceb69e6916869185d817d))
* **security:** add operation-bound proof, session revocation and account closure ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* seed a synthetic platform administrator ([#3048](https://github.com/damacus/med-tracker/issues/3048)) ([80f6941](https://github.com/damacus/med-tracker/commit/80f6941751f96b7f39cc856cfd6bd112948edd40))
* simplify Compose and Helm setup ([#3077](https://github.com/damacus/med-tracker/issues/3077)) ([0d76bf1](https://github.com/damacus/med-tracker/commit/0d76bf17f84db0b9cbf34894c89592361b60136f))
* **telemetry:** emit API dose outcome events ([#3043](https://github.com/damacus/med-tracker/issues/3043)) ([34d4bf8](https://github.com/damacus/med-tracker/commit/34d4bf82f84bc06ca10b6a9b157f4a11e294a1ee))
* trace dose refusals and confirmed rollbacks ([#3046](https://github.com/damacus/med-tracker/issues/3046)) ([6836019](https://github.com/damacus/med-tracker/commit/683601986c6a438ead9670c31ad303099d523586))
* **ui:** restore app drawer and account menu ([#2521](https://github.com/damacus/med-tracker/issues/2521)) ([a1e18b0](https://github.com/damacus/med-tracker/commit/a1e18b0172c398c18c33cf967e7857104692aa52))
* **wear:** add interactive navigation preview ([#2926](https://github.com/damacus/med-tracker/issues/2926)) ([774d75c](https://github.com/damacus/med-tracker/commit/774d75c8df44c2a5aa41ddd0916f7d952903b036))


### Bug Fixes

* allow dismissing the canary warning ([#2992](https://github.com/damacus/med-tracker/issues/2992)) ([c1527a8](https://github.com/damacus/med-tracker/commit/c1527a81567ae654e1742847deccd48eeb514eee))
* **android:** preserve Loco API error details ([#2925](https://github.com/damacus/med-tracker/issues/2925)) ([4075da6](https://github.com/damacus/med-tracker/commit/4075da684fc6965473e0ac7b392f4907a019a2a7))
* **api:** classify account profile operations by resource ([#2762](https://github.com/damacus/med-tracker/issues/2762)) ([780caff](https://github.com/damacus/med-tracker/commit/780caff5bfdccf22833a1786028c916f027021ca))
* **api:** declare schedule 304 and 500 responses ([#2979](https://github.com/damacus/med-tracker/issues/2979)) ([a621dbc](https://github.com/damacus/med-tracker/commit/a621dbc17576a98d5b54717397dda7dcdd9a23e7))
* **api:** describe implemented capabilities and mobile settings ([#2639](https://github.com/damacus/med-tracker/issues/2639)) ([5cfcad1](https://github.com/damacus/med-tracker/commit/5cfcad1c476f85ca3469329e6802fb10a18693eb))
* **api:** distinguish missing households and protect UI responses ([#2640](https://github.com/damacus/med-tracker/issues/2640)) ([ae1eef2](https://github.com/damacus/med-tracker/commit/ae1eef24d7a646c828c292760ee3047e149452a3))
* **api:** document the existing capabilities unavailable response ([#2790](https://github.com/damacus/med-tracker/issues/2790)) ([9a97fa0](https://github.com/damacus/med-tracker/commit/9a97fa002512bf7f6e19232ecdc1c6d92c96e16e))
* **api:** enforce shared GET and HEAD request limits ([#2623](https://github.com/damacus/med-tracker/issues/2623)) ([1800d85](https://github.com/damacus/med-tracker/commit/1800d858ef99e71edcf5e00cf5a0530616673dc6))
* **api:** keep profile failures private ([#2643](https://github.com/damacus/med-tracker/issues/2643)) ([73fa458](https://github.com/damacus/med-tracker/commit/73fa45843b0495a5ca21678e3d716ce1cb281575))
* **api:** preserve account session lifecycle contracts ([#2636](https://github.com/damacus/med-tracker/issues/2636)) ([2a34f46](https://github.com/damacus/med-tracker/commit/2a34f46984ea482252daca0ade1a158b4de5edfb))
* **api:** preserve native v1 wire identifiers and publish accurate capabilities ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **api:** require executed contract acceptance evidence ([#2633](https://github.com/damacus/med-tracker/issues/2633)) ([9fd7280](https://github.com/damacus/med-tracker/commit/9fd7280147dbb878afc287ecf9fba8bac21b41ee))
* **api:** retain request IDs on rate-limit responses ([#2637](https://github.com/damacus/med-tracker/issues/2637)) ([55862d2](https://github.com/damacus/med-tracker/commit/55862d29de791ad42b83c85c1c820c5259cd62c8))
* **api:** return 404 for out-of-scope preference reads ([#2506](https://github.com/damacus/med-tracker/issues/2506)) ([5f4ece6](https://github.com/damacus/med-tracker/commit/5f4ece63359da366b6f8a6fc309fbbb9d25edc73))
* **api:** return 404 for out-of-scope profile reads ([#2508](https://github.com/damacus/med-tracker/issues/2508)) ([484c35c](https://github.com/damacus/med-tracker/commit/484c35cc957935920e5f1ac971fdcd63ee93c7c9))
* **api:** validate age in application timezone ([#2499](https://github.com/damacus/med-tracker/issues/2499)) ([ce02755](https://github.com/damacus/med-tracker/commit/ce02755847cac913a794f3fc0bfc89e5d4201f7b))
* **api:** wrap malformed household path rejections in the error envelope ([#2791](https://github.com/damacus/med-tracker/issues/2791)) ([e6a3bd5](https://github.com/damacus/med-tracker/commit/e6a3bd54703c814a2fd66884ca498e7c9548a0ed))
* **auth:** authenticate canonical accounts without clinical actors ([#2760](https://github.com/damacus/med-tracker/issues/2760)) ([d5b534a](https://github.com/damacus/med-tracker/commit/d5b534a788a5e4887ee47e689f9fc6687905b249))
* **auth:** consume passkey challenges after first use ([a349bdc](https://github.com/damacus/med-tracker/commit/a349bdc94dc96dddb66a2e9e270a29493916d7f0))
* **auth:** keep production authentication and CSRF cookies secure behind HTTP proxies ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **auth:** retain split browser Cookie headers ([#2772](https://github.com/damacus/med-tracker/issues/2772)) ([541617f](https://github.com/damacus/med-tracker/commit/541617f34110cdf137758dd17adcbe4b55d65558))
* **auth:** reuse the validated development key and reject missing connection metadata ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **auth:** roll back recovery use and account changes when audit or notification writes fail ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **auth:** upgrade compatible session libraries together ([#2973](https://github.com/damacus/med-tracker/issues/2973)) ([f21b3b4](https://github.com/damacus/med-tracker/commit/f21b3b423b70858c406271271c46efe06b89c254))
* bind OAuth consent to selected household ([#2885](https://github.com/damacus/med-tracker/issues/2885)) ([6201e5f](https://github.com/damacus/med-tracker/commit/6201e5fac2cc161dbd8441e213ef1a18416363c6))
* **care:** reject incomplete frozen prescription adoption ([#3029](https://github.com/damacus/med-tracker/issues/3029)) ([fe499d6](https://github.com/damacus/med-tracker/commit/fe499d6446922d497210ecca02fdd73268d0b8c7))
* **care:** resolve medication occurrence timezone and calendar boundary gaps ([#2783](https://github.com/damacus/med-tracker/issues/2783)) ([052ec4f](https://github.com/damacus/med-tracker/commit/052ec4f8676c0272070b254db253ae32ac507648))
* **care:** stop legacy grants authorising edits ([#2883](https://github.com/damacus/med-tracker/issues/2883)) ([04f9218](https://github.com/damacus/med-tracker/commit/04f92188913c2e0af08e930cd1ba6cc30b104f19))
* check local whitespace before commits ([#2978](https://github.com/damacus/med-tracker/issues/2978)) ([3baf142](https://github.com/damacus/med-tracker/commit/3baf142d5a9f6ad2f69de4ef69e05de289a4b1c4))
* **ci:** provision each acceptance database ([#2830](https://github.com/damacus/med-tracker/issues/2830)) ([2f53971](https://github.com/damacus/med-tracker/commit/2f53971fcc5bd332883d299af56f611a26d5ecca))
* **ci:** read archive JUnit proof from workspace store ([#2770](https://github.com/damacus/med-tracker/issues/2770)) ([b06c2a9](https://github.com/damacus/med-tracker/commit/b06c2a90c1192f4bfea934b0cb936df4433a8a2c))
* **ci:** retain browser fixture ports during setup and align dates with the account timezone ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **ci:** reuse Rust coverage build cache ([#2804](https://github.com/damacus/med-tracker/issues/2804)) ([216a23f](https://github.com/damacus/med-tracker/commit/216a23fb63873afe2a18b71bd288d1f8d743d5ba))
* **ci:** wait for the exact dashboard search trigger to regain focus after closing ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* clarify capacity on new person forms ([#2920](https://github.com/damacus/med-tracker/issues/2920)) ([fb39790](https://github.com/damacus/med-tracker/commit/fb39790718d3b57e17f12f594399624c4a20d74e))
* clarify report summaries and empty days ([#2923](https://github.com/damacus/med-tracker/issues/2923)) ([4574bb5](https://github.com/damacus/med-tracker/commit/4574bb54377a2c871dea401ab97dff703f83041d))
* clarify schedule form validation ([#2916](https://github.com/damacus/med-tracker/issues/2916)) ([1313eb4](https://github.com/damacus/med-tracker/commit/1313eb489d3e50a65cb95f529aa367ca1eb39e86))
* clarify security audit events ([#3057](https://github.com/damacus/med-tracker/issues/3057)) ([5453f7c](https://github.com/damacus/med-tracker/commit/5453f7c11b9e35da7246d80560b391949cfbc669))
* clarify security entry forms ([#2922](https://github.com/damacus/med-tracker/issues/2922)) ([22569a7](https://github.com/damacus/med-tracker/commit/22569a74c95b32f9fbc711cf4adfc4caa8658e1f))
* configure production account email ([#3076](https://github.com/damacus/med-tracker/issues/3076)) ([5f06434](https://github.com/damacus/med-tracker/commit/5f06434ae58c9f1f9fe87091f06a35c9602e3539))
* correlate database errors with requests ([#2971](https://github.com/damacus/med-tracker/issues/2971)) ([2872057](https://github.com/damacus/med-tracker/commit/2872057ee72acfde61aa35f47543274c87d83bdd))
* **deps:** patch client TLS certificate checks ([#2828](https://github.com/damacus/med-tracker/issues/2828)) ([6477e06](https://github.com/damacus/med-tracker/commit/6477e0653aa3a88b3bc073b238f4931ff09277bf))
* **deps:** update dependency org.jetbrains.kotlinx:kotlinx-serialization-json to v1.12.0 ([#2815](https://github.com/damacus/med-tracker/issues/2815)) ([c0193cd](https://github.com/damacus/med-tracker/commit/c0193cd8e05925aa0e4e79b58da974823b888d01))
* **deps:** update navigation3 to v1.2.1 ([#3041](https://github.com/damacus/med-tracker/issues/3041)) ([efa0772](https://github.com/damacus/med-tracker/commit/efa0772a10aefbbe194bee41fc5207db05ab1d54))
* **deps:** update okhttp to v5.5.1 ([#2857](https://github.com/damacus/med-tracker/issues/2857)) ([16c2940](https://github.com/damacus/med-tracker/commit/16c294085b719ea1d97b6964b30d2b0cb41b42a2))
* **deps:** update rust crate axum_csrf to v0.12.0 ([#2878](https://github.com/damacus/med-tracker/issues/2878)) ([5bb9274](https://github.com/damacus/med-tracker/commit/5bb9274388dc781d96cc5b4de5c745984052518c))
* **deps:** update rust crate axum_session to v0.22.1 ([#3008](https://github.com/damacus/med-tracker/issues/3008)) ([fe955dd](https://github.com/damacus/med-tracker/commit/fe955ddc825dacb47459a9114a1350c1bb120de8))
* **deps:** update rust crate base64 to v0.23.1 ([#2465](https://github.com/damacus/med-tracker/issues/2465)) ([1de9343](https://github.com/damacus/med-tracker/commit/1de93430e239e508c358365d011205fd9ef1d624))
* **deps:** update rust crate cedar-policy to v4.13.0 ([#2466](https://github.com/damacus/med-tracker/issues/2466)) ([6b07a09](https://github.com/damacus/med-tracker/commit/6b07a09626f8324e53e928ffd0ec22579b1ce1c2))
* **deps:** update rust crate cedar-policy to v4.14.1 ([#3032](https://github.com/damacus/med-tracker/issues/3032)) ([9f5f3f3](https://github.com/damacus/med-tracker/commit/9f5f3f3736092bb5b228878478268d0e12310fed))
* **deps:** update rust crate headers to v0.4.2 ([#2463](https://github.com/damacus/med-tracker/issues/2463)) ([9e70f64](https://github.com/damacus/med-tracker/commit/9e70f648ce48140ca0cb548feb0050e95b0a9499))
* **deps:** update rust crate loco-rs to v1.3.1 ([#3059](https://github.com/damacus/med-tracker/issues/3059)) ([1cc1246](https://github.com/damacus/med-tracker/commit/1cc1246b58b167f013d9a85b63b736394a170038))
* **deps:** update rust crate lopdf to 0.46 ([#2839](https://github.com/damacus/med-tracker/issues/2839)) ([8a85e36](https://github.com/damacus/med-tracker/commit/8a85e366d2c49e712656104851f54987d5a0efa6))
* **deps:** update rust crate scraper to v0.27.0 ([#2567](https://github.com/damacus/med-tracker/issues/2567)) ([94f9b88](https://github.com/damacus/med-tracker/commit/94f9b88bd0e26612f60b65d49a5599e62ea9368e))
* **deps:** update rust crate scraper to v0.29.0 ([#2841](https://github.com/damacus/med-tracker/issues/2841)) ([810f065](https://github.com/damacus/med-tracker/commit/810f065478e9bdcf2218677e9eb0e44f8f4aad14))
* **deps:** update rust crate sghtmltopdf to v0.6.1 ([#2840](https://github.com/damacus/med-tracker/issues/2840)) ([aa16fa0](https://github.com/damacus/med-tracker/commit/aa16fa0853549f49eb1c5e5d7b45da267538bb5c))
* **deps:** update rust crate ulid to v3 ([#2467](https://github.com/damacus/med-tracker/issues/2467)) ([770fb58](https://github.com/damacus/med-tracker/commit/770fb586c6bf1723166d8037fd4cebacf6e441e3))
* **deps:** update rust crate webauthn-rs-core to v0.6.2 ([#3023](https://github.com/damacus/med-tracker/issues/3023)) ([1f3a9f1](https://github.com/damacus/med-tracker/commit/1f3a9f132c850e99d8e06aa25267ad52faaf52b6))
* **deps:** update rust crate zip to v9.0.4 ([#2750](https://github.com/damacus/med-tracker/issues/2750)) ([83437fc](https://github.com/damacus/med-tracker/commit/83437fcf91ae4950014609d95b5162da971a342b))
* **deps:** update rust crate zip to v9.1.2 ([#2934](https://github.com/damacus/med-tracker/issues/2934)) ([c0d6907](https://github.com/damacus/med-tracker/commit/c0d69071e1ca4a152481ba6e4679d4e86f28b54b))
* **deps:** update rust crate zip to v9.1.3 ([#2960](https://github.com/damacus/med-tracker/issues/2960)) ([e8cb04f](https://github.com/damacus/med-tracker/commit/e8cb04fa2ff2e02e3f84a63f8c522eb2896ebe7d))
* **deps:** update rust crate zip to v9.2.2 ([#3024](https://github.com/damacus/med-tracker/issues/3024)) ([2215fc0](https://github.com/damacus/med-tracker/commit/2215fc08516e96590199d3e07cdbdb4722fc12e9))
* **deps:** update rust crate zip to v9.3.0 ([#3036](https://github.com/damacus/med-tracker/issues/3036)) ([846bacc](https://github.com/damacus/med-tracker/commit/846bacc02c99cde1b7be438907f71b01e550b4c6))
* **deps:** update rust crate zip to v9.4.0 ([#3054](https://github.com/damacus/med-tracker/issues/3054)) ([1c291f8](https://github.com/damacus/med-tracker/commit/1c291f84b6be16ac742c5561f9a677d1839bcae4))
* **deps:** update rust crate zip to v9.4.1 ([#3058](https://github.com/damacus/med-tracker/issues/3058)) ([658729d](https://github.com/damacus/med-tracker/commit/658729d554a7655fd5b46b90c2a1cd6efb618145))
* **deps:** update rust crate zip to v9.5.0 ([#3069](https://github.com/damacus/med-tracker/issues/3069)) ([1f71cdd](https://github.com/damacus/med-tracker/commit/1f71cdd3c4551d7a99302ed3d8dbcc7140913a14))
* **docs:** document fresh credentials and session limits ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* execute task commands and count routine dashboard work ([#2135](https://github.com/damacus/med-tracker/issues/2135)) ([ecb4de2](https://github.com/damacus/med-tracker/commit/ecb4de292652f971161c0f4856075ed23edc77a8))
* fail closed when only non-human labels match a refresh term ([#3002](https://github.com/damacus/med-tracker/issues/3002)) ([18059e9](https://github.com/damacus/med-tracker/commit/18059e9ed9739c82376039a34e5be8f52991c20c))
* **finder:** enable searches after handlers are ready ([#2767](https://github.com/damacus/med-tracker/issues/2767)) ([591cc53](https://github.com/damacus/med-tracker/commit/591cc53c240b165e84e21969d8f5a8b270f85ef5))
* format the release introduction as paragraphs ([#3075](https://github.com/damacus/med-tracker/issues/3075)) ([ab339a1](https://github.com/damacus/med-tracker/commit/ab339a1d90c1d2bddbf5c13b789ce186598b4cdb))
* gate dependency licenses, bans and sources with cargo-deny ([#2997](https://github.com/damacus/med-tracker/issues/2997)) ([e87f19e](https://github.com/damacus/med-tracker/commit/e87f19e2e00b2e989baed2b4d67f33cccac025de))
* identify medicine and units in refills ([#2918](https://github.com/damacus/med-tracker/issues/2918)) ([2c4dde2](https://github.com/damacus/med-tracker/commit/2c4dde2ec824e1797eaec3b8c43a8b7734ed4ad4))
* improve barcode scanner feedback ([#3063](https://github.com/damacus/med-tracker/issues/3063)) ([60103c6](https://github.com/damacus/med-tracker/commit/60103c6bf4263a58ccdf56d8a84203bf6548192e))
* improve security audit filters ([#3055](https://github.com/damacus/med-tracker/issues/3055)) ([dcf33e4](https://github.com/damacus/med-tracker/commit/dcf33e4da4823ebd184a69db52ac36037f4f0407))
* keep medicine lookup feedback beside its search ([#2919](https://github.com/damacus/med-tracker/issues/2919)) ([94572f0](https://github.com/damacus/med-tracker/commit/94572f0f094db0d47950ee7533a5e108d4c9bb3a))
* let accounts create or join a household ([#2847](https://github.com/damacus/med-tracker/issues/2847)) ([5ebda6e](https://github.com/damacus/med-tracker/commit/5ebda6ec489da422e70a9ddb51da71f73ec0a203))
* **loco:** isolate storage transports and stabilise CI fixtures ([#2632](https://github.com/damacus/med-tracker/issues/2632)) ([fd24a22](https://github.com/damacus/med-tracker/commit/fd24a2202b8353377b6810993eccdb1d05ccde54))
* **logging:** exclude credential-bearing queries while retaining request diagnostics ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* match account names to visible labels ([#2886](https://github.com/damacus/med-tracker/issues/2886)) ([97ce3ec](https://github.com/damacus/med-tracker/commit/97ce3ecd223596aed7dea40dd2c84888bf0f4de3))
* match dose stock by catalogue identity ([#2983](https://github.com/damacus/med-tracker/issues/2983)) ([6b7c051](https://github.com/damacus/med-tracker/commit/6b7c051b1ec645049f1885afba564f0133c42f34))
* **medications:** wait for wizard readiness ([#2768](https://github.com/damacus/med-tracker/issues/2768)) ([77ff468](https://github.com/damacus/med-tracker/commit/77ff4680c47c3c51b43e910cd949a61971d4b23e))
* **nhs-dmd:** preserve primary import failures ([#2970](https://github.com/damacus/med-tracker/issues/2970)) ([fc74793](https://github.com/damacus/med-tracker/commit/fc747937dff7aca6275a4fe514c6270eec304069))
* **observability:** retain safe database error diagnostics ([#2745](https://github.com/damacus/med-tracker/issues/2745)) ([1acf91c](https://github.com/damacus/med-tracker/commit/1acf91c782ca14f0182ae20b0e531e92eb7c641b))
* own Rust build inputs (review manifests, web-push transport, ICU docs) ([#2996](https://github.com/damacus/med-tracker/issues/2996)) ([d6a6f0f](https://github.com/damacus/med-tracker/commit/d6a6f0f3beee6db9625640e8b8c3e2ea16ab75fc))
* preserve care when deleting locations ([#2879](https://github.com/damacus/med-tracker/issues/2879)) ([fb3e150](https://github.com/damacus/med-tracker/commit/fb3e1502444d8e51c03794de2cb8df99210916a3))
* preserve conflicts for malformed dose retries ([#2874](https://github.com/damacus/med-tracker/issues/2874)) ([ca68d06](https://github.com/damacus/med-tracker/commit/ca68d06580668b773cbfcdc27f8852eaf7db9cfd))
* preserve household choice button labels ([#2887](https://github.com/damacus/med-tracker/issues/2887)) ([682320c](https://github.com/damacus/med-tracker/commit/682320ca99e3254fd7d0d3bd917099138c206990))
* preserve safe diagnostics for database and storage failures ([#2998](https://github.com/damacus/med-tracker/issues/2998)) ([66d0a53](https://github.com/damacus/med-tracker/commit/66d0a5359b11fccd7c49970f6a4d2746e01e9d6b))
* **push:** reject malformed VAPID private keys without panicking ([#2385](https://github.com/damacus/med-tracker/issues/2385)) ([5f41f8c](https://github.com/damacus/med-tracker/commit/5f41f8cffbb2b275f4f0bc8baa2dead47e9c94a9))
* **rails:** build migration image for test preflight ([#2743](https://github.com/damacus/med-tracker/issues/2743)) ([e238a18](https://github.com/damacus/med-tracker/commit/e238a187f581b1588313d1fb5a4bde1824695c07))
* recheck reminder authority immediately before provider send ([#2786](https://github.com/damacus/med-tracker/issues/2786)) ([fd396cf](https://github.com/damacus/med-tracker/commit/fd396cf6d21cb754540c72bc6b3234a17caffa4e))
* recheck shared-care reminders and avoid duplicate reads ([#3030](https://github.com/damacus/med-tracker/issues/3030)) ([4f77e4a](https://github.com/damacus/med-tracker/commit/4f77e4a5746f9eeb45822302466832739acf80e7))
* recover from incomplete sign-in links ([#2924](https://github.com/damacus/med-tracker/issues/2924)) ([36b1574](https://github.com/damacus/med-tracker/commit/36b15745b18d0603647e44fda84526cdd79ba1f0))
* reject extra invitation fields ([#3027](https://github.com/damacus/med-tracker/issues/3027)) ([062a90f](https://github.com/damacus/med-tracker/commit/062a90fc6c20863e451f0f4f46295ca222613026))
* render shared navigation header immediately ([#3052](https://github.com/damacus/med-tracker/issues/3052)) ([ab3af2d](https://github.com/damacus/med-tracker/commit/ab3af2d0838fe138f9ec17f956649beefc1d7dbc))
* **reports:** enforce authentication revocation during PDF downloads ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* restore dashboard focus after dose cancellation ([#2917](https://github.com/damacus/med-tracker/issues/2917)) ([27ff1eb](https://github.com/damacus/med-tracker/commit/27ff1eb6886e3cdf9f4b46f511d865ce099e9742))
* restore the established login layout ([#2915](https://github.com/damacus/med-tracker/issues/2915)) ([ac1a3d7](https://github.com/damacus/med-tracker/commit/ac1a3d7f73c4454bf20dac6c0b7375d2dca0330f))
* **reviews:** wait for filter control readiness ([#2766](https://github.com/damacus/med-tracker/issues/2766)) ([0672427](https://github.com/damacus/med-tracker/commit/06724276ff36df417e1d44378eaed54e62b328d6))
* revoke legacy access grants when guardian authority is withdrawn ([#3004](https://github.com/damacus/med-tracker/issues/3004)) ([c90469e](https://github.com/damacus/med-tracker/commit/c90469ec673f0069f4b779719d165a4d46388a01))
* run scheduled tasks in shell-free images ([#2911](https://github.com/damacus/med-tracker/issues/2911)) ([8312ba9](https://github.com/damacus/med-tracker/commit/8312ba9a577c79d4f399dd2115cc14fcf5da0082))
* **rust:** delegate auth and close write races ([bb73d58](https://github.com/damacus/med-tracker/commit/bb73d5877adcf9cf5181a53ea778658e080a089a))
* **rust:** scope contract storage overlay to defined services ([#2379](https://github.com/damacus/med-tracker/issues/2379)) ([7a8e885](https://github.com/damacus/med-tracker/commit/7a8e885804c90f41e26e4eaecf17a52df082f8ca))
* **security:** make browser session records and audit references non-reusable digests ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* **security:** remove RustCrypto RSA from push dependencies ([85af9da](https://github.com/damacus/med-tracker/commit/85af9da02e2200f1c094e5d7c144b81c7beed5a8))
* **seed:** use native Loco entity fixtures ([#2829](https://github.com/damacus/med-tracker/issues/2829)) ([e44bd5a](https://github.com/damacus/med-tracker/commit/e44bd5a055ede9aa4d9a5c040b490c388ae5b095))
* serve the app favicon ([#2880](https://github.com/damacus/med-tracker/issues/2880)) ([954bcf9](https://github.com/damacus/med-tracker/commit/954bcf94776fa369334414a383562386e533df9f))
* **sessions:** enforce seven-day idle and thirty-day maximum native login expiry ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* simplify navigation and profile settings ([#3071](https://github.com/damacus/med-tracker/issues/3071)) ([a1527cf](https://github.com/damacus/med-tracker/commit/a1527cf13ea636ad490254c4b7c5f04ce75466c5))
* simplify signed-out navigation ([#2993](https://github.com/damacus/med-tracker/issues/2993)) ([a4036c9](https://github.com/damacus/med-tracker/commit/a4036c9c1bf486c0e82c53880957e861417def21))
* soften the login passkey outline ([#2921](https://github.com/damacus/med-tracker/issues/2921)) ([17f1ac0](https://github.com/damacus/med-tracker/commit/17f1ac05c7d975f6b5f67239d5ffebe201f4b5fe))
* stop restoring portable location memberships ([#2875](https://github.com/damacus/med-tracker/issues/2875)) ([bf4c241](https://github.com/damacus/med-tracker/commit/bf4c241a843242ad91cf79f95352d3774709286c))
* **support:** expire sessions atomically with complete audit history ([#2764](https://github.com/damacus/med-tracker/issues/2764)) ([5853367](https://github.com/damacus/med-tracker/commit/5853367cb4aaabcdf791eaa482bb9e1488728d8c))
* **test:** confirm process exit after signal refusal ([#2758](https://github.com/damacus/med-tracker/issues/2758)) ([8ad9e99](https://github.com/damacus/med-tracker/commit/8ad9e995085298316355c44ac75e15a96d50290b))
* **test:** guard owned Compose fixtures ([#2953](https://github.com/damacus/med-tracker/issues/2953)) ([d698569](https://github.com/damacus/med-tracker/commit/d69856911078c2e77811587e132d36226f48eb06))
* **ui:** clarify care forms and actions ([#2474](https://github.com/damacus/med-tracker/issues/2474)) ([7a8c6f6](https://github.com/damacus/med-tracker/commit/7a8c6f6b5c07c62a81c9d5a5c7e3202bd0ef8b30))
* **ui:** finish People and layout journeys ([#2855](https://github.com/damacus/med-tracker/issues/2855)) ([82ca6d7](https://github.com/damacus/med-tracker/commit/82ca6d7193087a0b0ebfe3a0fc3b7bdb7f7c17b2))
* **ui:** improve report table readability and focus ([#2940](https://github.com/damacus/med-tracker/issues/2940)) ([5f2f857](https://github.com/damacus/med-tracker/commit/5f2f8578b96ea364761acfb5d4ac372fa8195d79))
* **ui:** keep success flash visible until navigation ([#2380](https://github.com/damacus/med-tracker/issues/2380)) ([1e63a7f](https://github.com/damacus/med-tracker/commit/1e63a7faf897c7b21411264ec7bd2a8d859cda69))
* **ui:** move Appearance above login card ([#2939](https://github.com/damacus/med-tracker/issues/2939)) ([1fde722](https://github.com/damacus/med-tracker/commit/1fde72235416b97ed370f696458773561cccc0ee))
* **ui:** separate health history export controls ([#2938](https://github.com/damacus/med-tracker/issues/2938)) ([3e9770e](https://github.com/damacus/med-tracker/commit/3e9770e0ad232ae7b94c34590d02a6502c92b49b))
* **ui:** wrap account-security navigation without horizontal overflow on narrow screens ([5784650](https://github.com/damacus/med-tracker/commit/578465046e0344e0f8af6575ee3da467c3c5a3e2))
* upgrade MedTracker to Loco 1.3 ([#3045](https://github.com/damacus/med-tracker/issues/3045)) ([0932341](https://github.com/damacus/med-tracker/commit/09323419bf31873ebe3f9d3fc3f2a7a314028a04))
* use DaisyUI navigation and search components ([#2937](https://github.com/damacus/med-tracker/issues/2937)) ([0ad30eb](https://github.com/damacus/med-tracker/commit/0ad30eb24afe30d4f26c2ff71c62f59f65c839e4))
* use guardian authority for portable reads ([#2869](https://github.com/damacus/med-tracker/issues/2869)) ([bf34de8](https://github.com/damacus/med-tracker/commit/bf34de89caf2b524221abf84ddc346760ca98015))


### Performance Improvements

* **ci:** split and reuse Loco test stages ([#2560](https://github.com/damacus/med-tracker/issues/2560)) ([22ed193](https://github.com/damacus/med-tracker/commit/22ed193ccdd7a4b93d6e789a41326c9d21da7775))
* migrate API fixtures once per test run ([#2945](https://github.com/damacus/med-tracker/issues/2945)) ([7d43144](https://github.com/damacus/med-tracker/commit/7d431445ef686296a06349685d5fb006eaa4962a))
* skip unused dashboard history reads ([#2912](https://github.com/damacus/med-tracker/issues/2912)) ([4529ec1](https://github.com/damacus/med-tracker/commit/4529ec1ceb9902ce9468f7efc0e6f3fd2c8e2fc8))

## [0.5.35](https://github.com/damacus/med-tracker/compare/v0.5.34...v0.5.35) (2026-10-02)


### Bug Fixes

* **deps:** update leptodon and leptodon-proc-macros together ([#2375](https://github.com/damacus/med-tracker/issues/2375)) ([d9d4499](https://github.com/damacus/med-tracker/commit/d9d44994f3ebbc327bafd169192b12c9cb74524e))
* **deps:** update rust crate lopdf to 0.45 ([#2320](https://github.com/damacus/med-tracker/issues/2320)) ([881d919](https://github.com/damacus/med-tracker/commit/881d919589952d2671ac690cea46280540e024c3))
* **deps:** update rust crate tower-http to 0.7 ([#2340](https://github.com/damacus/med-tracker/issues/2340)) ([dd10966](https://github.com/damacus/med-tracker/commit/dd10966149515e93a4ec2a4fdda63f4613ee3218))
* **deps:** update sha2, hmac, pbkdf2 and p256 together ([#2374](https://github.com/damacus/med-tracker/issues/2374)) ([4da213c](https://github.com/damacus/med-tracker/commit/4da213c74457da71afefea421bbe843326839c3d))

## [0.5.34](https://github.com/damacus/med-tracker/compare/v0.5.33...v0.5.34) (2026-10-02)


### Features

* **dashboard:** add read-only Rust household overview ([#2307](https://github.com/damacus/med-tracker/issues/2307)) ([026c27e](https://github.com/damacus/med-tracker/commit/026c27e2ff8888b5c2455fd2eccf19dc419d763a))
* **rust:** add household management forms ([#2346](https://github.com/damacus/med-tracker/issues/2346)) ([6aed612](https://github.com/damacus/med-tracker/commit/6aed612468d873a90fdbb4de6bdbfc3a33d29062))


### Bug Fixes

* **deps:** update rust crate aes-gcm to 0.11 ([#2315](https://github.com/damacus/med-tracker/issues/2315)) ([4f2eda3](https://github.com/damacus/med-tracker/commit/4f2eda3f73d14286862cb9b4c31d3ddcc3705502))
* **deps:** update rust crate base64 to 0.23 ([#2316](https://github.com/damacus/med-tracker/issues/2316)) ([d3864c6](https://github.com/damacus/med-tracker/commit/d3864c64836bd43b911c74ae4174e8fad789273e))
* **deps:** update rust crate sea-orm to v2.0.4 ([#2314](https://github.com/damacus/med-tracker/issues/2314)) ([92bef60](https://github.com/damacus/med-tracker/commit/92bef60530cc7099b9b528b9545fe2bce6cc07b5))
* **rust:** complete household medication port compatibility ([#2370](https://github.com/damacus/med-tracker/issues/2370)) ([476842c](https://github.com/damacus/med-tracker/commit/476842ceb30bd0ff0cd26de1bb7de3e79f798ee6))

## [0.5.33](https://github.com/damacus/med-tracker/compare/v0.5.32...v0.5.33) (2026-09-30)


### Features

* **rust:** complete the documented MedTracker API ([#2302](https://github.com/damacus/med-tracker/issues/2302)) ([91d7f7e](https://github.com/damacus/med-tracker/commit/91d7f7e687ba71b3b65aea9ed9f9ca09be1d28ac))


### Bug Fixes

* **auth:** complete mobile sign-in consent ([#2287](https://github.com/damacus/med-tracker/issues/2287)) ([b6ebc98](https://github.com/damacus/med-tracker/commit/b6ebc9882896c5f5a31434aa8150496def41c79d))
* **deps:** update dependency androidx.core:core-ktx to v1.19.1 ([#2291](https://github.com/damacus/med-tracker/issues/2291)) ([ef75b17](https://github.com/damacus/med-tracker/commit/ef75b17e616b19b8ec74b79960b656041f9416c9))
* **deps:** update rust crate bcrypt to 0.19 ([#2317](https://github.com/damacus/med-tracker/issues/2317)) ([5f16cbf](https://github.com/damacus/med-tracker/commit/5f16cbf1d2c5e596536d7369ef1392877d814026))
* **deps:** update rust crate getrandom to 0.4 ([#2318](https://github.com/damacus/med-tracker/issues/2318)) ([cfe6527](https://github.com/damacus/med-tracker/commit/cfe6527ac8d60c8869197006dce6a35201cb3fa2))
* **deps:** update rust crate scraper to 0.27 ([#2322](https://github.com/damacus/med-tracker/issues/2322)) ([859d3d7](https://github.com/damacus/med-tracker/commit/859d3d7575301dbc3e4f11ef8db0955d7acba004))
* **deps:** update rust crate zip to v8 ([#2324](https://github.com/damacus/med-tracker/issues/2324)) ([06844ec](https://github.com/damacus/med-tracker/commit/06844ecbf9106bb640fdbe0b334fadae14a58646))

## [0.5.32](https://github.com/damacus/med-tracker/compare/v0.5.31...v0.5.32) (2026-09-23)


### Bug Fixes

* **auth:** resume mobile sign-in after expiry ([#2284](https://github.com/damacus/med-tracker/issues/2284)) ([821878f](https://github.com/damacus/med-tracker/commit/821878f534670dd93f15823eb98dfeb4e9596222))
* **oauth:** restore canary public mobile clients ([#2281](https://github.com/damacus/med-tracker/issues/2281)) ([319550a](https://github.com/damacus/med-tracker/commit/319550ad0a720180d46d7e7fa85e3237957762e9))

## [0.5.31](https://github.com/damacus/med-tracker/compare/v0.5.30...v0.5.31) (2026-09-20)


### Bug Fixes

* **tasks:** env transport through internal:run, container-eval CMD, db pre-start ([#2270](https://github.com/damacus/med-tracker/issues/2270)) ([3c0f7fc](https://github.com/damacus/med-tracker/commit/3c0f7fc1078fd43ce193cba1e9fe88bb792ce91a))
* **tasks:** run every internal helper call instead of deduplicating ([#2268](https://github.com/damacus/med-tracker/issues/2268)) ([2732ca9](https://github.com/damacus/med-tracker/commit/2732ca9a030912031a919ba28ca32a855afba07c))

## [0.5.30](https://github.com/damacus/med-tracker/compare/v0.5.29...v0.5.30) (2026-09-19)


### Bug Fixes

* **auth:** require S256 for mobile sign-in ([#2262](https://github.com/damacus/med-tracker/issues/2262)) ([f32b9e0](https://github.com/damacus/med-tracker/commit/f32b9e0d929e92d3587457602e6510975d764d8c))

## [0.5.29](https://github.com/damacus/med-tracker/compare/v0.5.28...v0.5.29) (2026-09-17)


### Features

* **auth:** add configurable Rodauth mobile login ([10bd896](https://github.com/damacus/med-tracker/commit/10bd896b4b22d571f9b338e08455266aadd7d319))
* **skill:** separate judgement from verification ([1013ddb](https://github.com/damacus/med-tracker/commit/1013ddb5abd2a21d801800eabd80df84a5e1907b))


### Bug Fixes

* **admin-users:** select the visible membership role ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))
* **ai:** reject unsupported Azure configuration ([0c0e0a3](https://github.com/damacus/med-tracker/commit/0c0e0a31c23e05ca5cfdfd7f798db905fc95ec81))
* **android:** bound APK packaging workers ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **api:** return app token validation errors ([97d2c65](https://github.com/damacus/med-tracker/commit/97d2c653172b586d29b2912c2c1c89f904052c6f))
* batch dashboard and inventory queries ([8828122](https://github.com/damacus/med-tracker/commit/8828122312d0fbb1ec78b3defbf9f979ff5b9e5a))
* **ci:** harden runtime and validation lanes ([#2228](https://github.com/damacus/med-tracker/issues/2228)) ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **ci:** keep sharding without mandatory timing entries ([#2242](https://github.com/damacus/med-tracker/issues/2242)) ([5f75af7](https://github.com/damacus/med-tracker/commit/5f75af7ae1ac87414b5259eba78616cdaa53aa32))
* **ci:** require UI-scoped Lighthouse validation ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **dashboard:** wait for the direct-dose dialog ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))
* **deps:** update dependency androidx.compose:compose-bom to v2026.09.00 ([#2110](https://github.com/damacus/med-tracker/issues/2110)) ([422a08a](https://github.com/damacus/med-tracker/commit/422a08a3109671990bb1d59bf8f9de87e5dd9b62))
* **historical-dose:** wait for the trigger-owned dialog ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))
* **mobile:** resolve conflict markers, stock removal API flow, and null enum deserialization ([#2220](https://github.com/damacus/med-tracker/issues/2220)) ([9ab2fbf](https://github.com/damacus/med-tracker/commit/9ab2fbfd81db135b7510d8c16a81bbb433bc7dd4))
* **mobile:** Various changes for Andrdoi mobile app ([#2211](https://github.com/damacus/med-tracker/issues/2211)) ([21fad78](https://github.com/damacus/med-tracker/commit/21fad781bcfc4c43b47d2e24b5c9fd0f2b02bc1e))
* **playwright:** align the Ruby client and browser runtime ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **schedules:** wait for the open medication combobox ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))
* **test:** refresh mounted Playwright dependencies ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))
* **test:** stabilise browser workflows and Playwright preflight ([#2223](https://github.com/damacus/med-tracker/issues/2223)) ([5f2c184](https://github.com/damacus/med-tracker/commit/5f2c184b560b4412a55004e3026dcbc58514751f))


### Performance Improvements

* **ci:** balance browser examples from measured timings ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **ci:** balance non-browser tests and collate coverage ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **test:** reduce audit-log rate-limit workload ([26ec3b3](https://github.com/damacus/med-tracker/commit/26ec3b361b6c689a5f41c8cf7f5baa9b4c601268))
* **test:** remove redundant suite work ([#2213](https://github.com/damacus/med-tracker/issues/2213)) ([279b09b](https://github.com/damacus/med-tracker/commit/279b09b4ca042dcad86090dc84781787593dea59))

## [0.5.28](https://github.com/damacus/med-tracker/compare/v0.5.27...v0.5.28) (2026-09-09)


### Features

* **android:** add pause reasons and history ([#2150](https://github.com/damacus/med-tracker/issues/2150)) ([44137dc](https://github.com/damacus/med-tracker/commit/44137dc20103dbf43dfea8822d040933745ef9a5))
* **api:** accept verified household invitations safely ([ab03953](https://github.com/damacus/med-tracker/commit/ab039532f1d8245879f39a23ada46e8f75f69dd0))
* **api:** advertise scheduled dose outcome support ([ce0b967](https://github.com/damacus/med-tracker/commit/ce0b967ef8d2d07f3a1faade5725628f4ec7ad67))
* **api:** correct scheduled dose outcomes with audit history ([194d80b](https://github.com/damacus/med-tracker/commit/194d80bd383327121ed7d5c39455dc24a2acc2e5))
* **api:** expose audited medication review decisions ([661e4d1](https://github.com/damacus/med-tracker/commit/661e4d1c34f1466d971a0a53e27922250ac8ca2b))
* **api:** expose pause lifecycle and sync ([#2148](https://github.com/damacus/med-tracker/issues/2148)) ([24c7db9](https://github.com/damacus/med-tracker/commit/24c7db98f331912f1c5c23deda679a0ed5034c46))
* **api:** list scheduled dose occurrences ([a303d20](https://github.com/damacus/med-tracker/commit/a303d20021ccf3b274f6a46e5e23d4d880d4a84f))
* **api:** manage locations and person memberships ([4bbae14](https://github.com/damacus/med-tracker/commit/4bbae1408857be695405d9795f457db9637b1ac9))
* **api:** protect current profile avatar operations ([992fbf5](https://github.com/damacus/med-tracker/commit/992fbf55cc8721f70db15cfc28e53aa4e7938ce0))
* **api:** provide protected health and review reports ([ef06e72](https://github.com/damacus/med-tracker/commit/ef06e726e5318d5e722d4461bdda4a5d2167de29))
* **api:** record and list medication stock removals ([f92a72a](https://github.com/damacus/med-tracker/commit/f92a72af1d1c5d3ed2e393523fb5deca07a61c61))
* **api:** record scheduled doses as not taken ([677fa6c](https://github.com/damacus/med-tracker/commit/677fa6cd3093b11a199a91454712f7d51fc8df90))
* **api:** resend invitations with fresh authority ([23f4d0d](https://github.com/damacus/med-tracker/commit/23f4d0d8f8e99f0fb414a9acaa1ad3fe27a26149))
* **api:** save current profile preferences atomically ([74fbd29](https://github.com/damacus/med-tracker/commit/74fbd29994ced5e5606e666470aa4207eaa992c3))
* **api:** support routine dose outcomes ([da57485](https://github.com/damacus/med-tracker/commit/da57485fad35e9f85fe582e1d02d4c87c02abde0))
* **dashboard:** show direct routine dose outcomes ([15e2199](https://github.com/damacus/med-tracker/commit/15e2199bc8bc1a3bb9459b996fb60fd54897d42a))
* **dashboard:** show resolved dose outcomes separately ([d3a6c7b](https://github.com/damacus/med-tracker/commit/d3a6c7b3814da6ba3d83c92b3dc64490af8c304b))
* **doses:** correct not-taken decisions from the dashboard ([e5da309](https://github.com/damacus/med-tracker/commit/e5da309906ad142f3ee6cff662fb9fa8ca61a22d))
* **doses:** correct routine decisions through the web ([e236d7e](https://github.com/damacus/med-tracker/commit/e236d7e820c802c4f2a31f2d172ed50cf1d6f04a))
* **doses:** link outcomes through canonical dose recording ([89a0484](https://github.com/damacus/med-tracker/commit/89a048451ce14b2580cfaedfe01cc2154283c507))
* **doses:** preserve saved cycle boundaries ([40c79ba](https://github.com/damacus/med-tracker/commit/40c79ba9ee00ce85321e8a9d0d700aea4e1a9a63))
* **doses:** project direct routine cycle occurrences ([80edc43](https://github.com/damacus/med-tracker/commit/80edc43c7bf2aa8a896578264987768b718981b7))
* **doses:** project expected dose occurrences ([2458269](https://github.com/damacus/med-tracker/commit/2458269436e0ea91f177f006608a57ccb613d578))
* **doses:** record not-taken outcomes from the dashboard ([93e8cfc](https://github.com/damacus/med-tracker/commit/93e8cfc388b9f666ab24660322e5f892c1400061))
* **doses:** record routine not-taken decisions on the web ([78af7de](https://github.com/damacus/med-tracker/commit/78af7de92e5b3bad9da7d1ea439a58a76f84ae4c))
* **doses:** resolve direct routine outcomes through shared rules ([913403e](https://github.com/damacus/med-tracker/commit/913403e4e90991e2033930fc5903dd005601b142))
* **doses:** resolve not-taken outcomes ([f6ddc91](https://github.com/damacus/med-tracker/commit/f6ddc91d2dbb94286a9f2663916f8d786a4b9b7e))
* **doses:** store attributable dose outcomes ([a64e340](https://github.com/damacus/med-tracker/commit/a64e340dd5fa77b6b133aff1de811630dfb45e16))
* **insights:** distinguish missed routine cycles ([65786ac](https://github.com/damacus/med-tracker/commit/65786ac120a1d915305eccb424e9b7911d75404b))
* **inventory:** record stock removals ([#2142](https://github.com/damacus/med-tracker/issues/2142)) ([8ff1a00](https://github.com/damacus/med-tracker/commit/8ff1a003668a33390da3a3b2914f812aa3a7ab3d))
* **portability:** export saved dose outcomes in v2 bundles ([24ae998](https://github.com/damacus/med-tracker/commit/24ae998e2a9369d7b6b34040f227c40a5c4d29a2))
* **portability:** restore saved dose outcomes from v2 bundles ([f5e4233](https://github.com/damacus/med-tracker/commit/f5e42335c43b49d33e083f837531491eba319736))
* **portable:** preserve routine dose outcome windows ([6e5c66f](https://github.com/damacus/med-tracker/commit/6e5c66fc569edffd444785c51dcbb52ac0a11bc7))
* **portable:** retain pause history ([#2147](https://github.com/damacus/med-tracker/issues/2147)) ([be6f420](https://github.com/damacus/med-tracker/commit/be6f420596df4ab18787aa6326c9a2cfd6c2f8ca))
* **reminders:** honour direct routine dose outcomes ([440c154](https://github.com/damacus/med-tracker/commit/440c154d276a283d3de65920b3d385848d5b75f8))
* **reports:** classify scheduled dose outcomes separately ([2f415ef](https://github.com/damacus/med-tracker/commit/2f415efceae6e4bc3c865462cf6068c2bf59b152))
* **reports:** show not-taken outcomes in health history ([3a2305e](https://github.com/damacus/med-tracker/commit/3a2305e80d7ce3c4a8b8244d7b46201ab572324b))
* **reports:** show routine cycles in reports and history ([07e2823](https://github.com/damacus/med-tracker/commit/07e2823ae06ddf26072e74a7985304dd857419fa))
* **reports:** summarise routine dose cycles separately ([69069fc](https://github.com/damacus/med-tracker/commit/69069fc55bb667de6f8c31f9fad38a43f56bd51e))
* **sync:** expose saved dose outcomes in snapshots and changes ([1acd7ac](https://github.com/damacus/med-tracker/commit/1acd7ac5d1acbfb4b3548b33e6b364323bcf91c6))
* **sync:** link queued takes to scheduled occurrences ([91a5805](https://github.com/damacus/med-tracker/commit/91a58050ba18b5522b58c505e16f57e9ccc81200))
* **sync:** queue versioned dose outcome decisions ([d1a8f1a](https://github.com/damacus/med-tracker/commit/d1a8f1a552cbf89ef3d43c4837ec58a48df08ee4))
* **sync:** replay assignment pause and reorder actions ([98441e3](https://github.com/damacus/med-tracker/commit/98441e3068a30b4584e4b64b63b16fa425ab5afd))
* **sync:** replay care records and medication reviews ([2f0cbc2](https://github.com/damacus/med-tracker/commit/2f0cbc23285e699b8f208deac54e8a64ce12283b))
* **sync:** replay inventory and stock operations ([e2e21bc](https://github.com/damacus/med-tracker/commit/e2e21bce6640d14fe85f69145fe6db34cf80ae62))
* **sync:** support routine dose outcomes and take replay ([8ca4050](https://github.com/damacus/med-tracker/commit/8ca4050b6885ddc891772ca8e5af64ae92147600))
* **web:** collect and retain pause reasons ([#2149](https://github.com/damacus/med-tracker/issues/2149)) ([d968ee3](https://github.com/damacus/med-tracker/commit/d968ee34956e4c9c371b7d0b941d871e56cf6073))


### Bug Fixes

* **android:** include pause operations in sync capabilities ([40a5b04](https://github.com/damacus/med-tracker/commit/40a5b04e746d1655b3e526e77f635b24425f73a6))
* **api:** accept documented stock source IDs for dose corrections ([89bcb34](https://github.com/damacus/med-tracker/commit/89bcb3468add431bd1cf8d8d5669bbdf741b66a2))
* **api:** bind tenant context before recording session activity ([05691ad](https://github.com/damacus/med-tracker/commit/05691adedbe9602e46ba5cc103067eea8c9e775c))
* **api:** preserve merged pause and dose contracts ([396bb4d](https://github.com/damacus/med-tracker/commit/396bb4d4928c564b5d119d63013c001a6a670032))
* **api:** preserve merged pause and dose contracts ([26d556a](https://github.com/damacus/med-tracker/commit/26d556a2d1b36a9b50f691c86576bdaad2f548bd))
* **api:** preserve merged pause and dose contracts ([4266cce](https://github.com/damacus/med-tracker/commit/4266cce217909846e8186fa6778fa559d2cb616d))
* **api:** preserve merged pause and dose contracts ([2fdda76](https://github.com/damacus/med-tracker/commit/2fdda76d84ab20cc7e557897b7a9463c020e0798))
* **api:** protect dose replacement with the observed version ([7f32340](https://github.com/damacus/med-tracker/commit/7f323408c1b5ed0e777e4cd6718d961d358cc94d))
* **api:** return the exact saved dose occurrence with its version ([d386187](https://github.com/damacus/med-tracker/commit/d3861870b563c792e599c8f01e3abf3fc82093ee))
* **dashboard:** exclude obsolete outcomes from current progress ([4ed7054](https://github.com/damacus/med-tracker/commit/4ed7054d3883e1976b82f2bf5951e7a2b7172026))
* **dashboard:** ignore obsolete routine positions in current progress ([efcdb44](https://github.com/damacus/med-tracker/commit/efcdb442b1e6097cab809797b3ae6b9616274ae7))
* **doses:** match full occurrence identity across cycle changes ([ec8ffbc](https://github.com/damacus/med-tracker/commit/ec8ffbc6d0e6dbd544ec33b4e865d2eb9ed6e37a))
* **doses:** preserve correction access across routine cycle changes ([87d5e90](https://github.com/damacus/med-tracker/commit/87d5e9008264282e8bf8dcffcef1baa98f90a80b))
* **doses:** retain clinical outcomes on migration rollback ([494856c](https://github.com/damacus/med-tracker/commit/494856ceef94a6b336d2f9e1bdea42805dfc8519))
* **import:** reject duplicate immutable dose take links ([90d86ed](https://github.com/damacus/med-tracker/commit/90d86eda988ca818edd17d7167a079d4cc9fb549))
* **insights:** distinguish explained dose outcomes from misses ([bc210cc](https://github.com/damacus/med-tracker/commit/bc210cc80223e1623a3ea55078d1694e041790da))
* **locations:** retain locations referenced by historical takes ([805801d](https://github.com/damacus/med-tracker/commit/805801d15c9224b79ba30a91c694394c924fec5a))
* **portability:** include dose outcomes in hosted household exports ([a003db9](https://github.com/damacus/med-tracker/commit/a003db98f8be0e4cecac6c3804f3d625998cd4a9))
* **portability:** include dose outcomes in hosted household exports ([0323621](https://github.com/damacus/med-tracker/commit/032362116149db1dcec695e4f893eaa9531f8371))
* **portability:** validate links against stored medication takes ([2827304](https://github.com/damacus/med-tracker/commit/28273049f10c68688b22708a19cf9f9644d7779d))
* **reminders:** allocate legacy takes across open dose slots ([c8182cc](https://github.com/damacus/med-tracker/commit/c8182cca5e9086a7c43ecd16aa38d2d9fd694171))
* **reminders:** ignore obsolete routine positions after cycle edits ([6e26cfd](https://github.com/damacus/med-tracker/commit/6e26cfdd4dbf6dc86e651696036f9395e120babc))
* **reminders:** retain unresolved routine doses after a take ([fe7d27c](https://github.com/damacus/med-tracker/commit/fe7d27c7f2c603dd7e33928dbca9bd052693c47f))
* **reminders:** suppress resolved dose occurrences ([530dbd1](https://github.com/damacus/med-tracker/commit/530dbd1443eb66db46cfef515da9bf1b86322ac1))
* **reports:** preserve occurrence identities in outcome history ([2a75b91](https://github.com/damacus/med-tracker/commit/2a75b910c864a72fe6d736983126ee85fe6eef5a))
* **sync:** recheck authority before cached batch replay ([7763f75](https://github.com/damacus/med-tracker/commit/7763f75aba1385576026ca261c930fb9e977bf41))
* **sync:** recheck visibility of cached medicine creations ([e2aecc8](https://github.com/damacus/med-tracker/commit/e2aecc887f5d9eef39606a06ce7353e23da6f07d))
* **tenancy:** restore outer database context after nested work ([efc94cd](https://github.com/damacus/med-tracker/commit/efc94cd053f12d4a321cd95bc596f7ced642c291))

## [0.5.27](https://github.com/damacus/med-tracker/compare/v0.5.26...v0.5.27) (2026-09-08)


### Features

* **notifications:** deliver private iOS alerts ([#2101](https://github.com/damacus/med-tracker/issues/2101)) ([0d7d015](https://github.com/damacus/med-tracker/commit/0d7d015a41ea7fd1f6219a855932d54df5ac73e3))


### Bug Fixes

* **deps:** consolidate dependency updates ([#2141](https://github.com/damacus/med-tracker/issues/2141)) ([39fff36](https://github.com/damacus/med-tracker/commit/39fff366a36a307b048eaedc9d1e1f63694deffb))
* **offline:** account for pending stock use ([#2131](https://github.com/damacus/med-tracker/issues/2131)) ([cb08198](https://github.com/damacus/med-tracker/commit/cb08198db5e092388554bfa628adc23b1f2ccc64))
* **offline:** batch eligibility and match stock quantities ([#2138](https://github.com/damacus/med-tracker/issues/2138)) ([72b0c6d](https://github.com/damacus/med-tracker/commit/72b0c6d34657b49e4b048363924161e3edeaca68))
* **offline:** close reads and hide ineffective retries ([#2136](https://github.com/damacus/med-tracker/issues/2136)) ([6a419dc](https://github.com/damacus/med-tracker/commit/6a419dc2a310b45335f517d9e6175123ee18d777))
* **offline:** preserve doses across sync failures ([#2130](https://github.com/damacus/med-tracker/issues/2130)) ([9739e7b](https://github.com/damacus/med-tracker/commit/9739e7bec3d66e507f5266fe9acba5221feb3f5f))
* **offline:** reserve stock atomically across browser contexts ([#2137](https://github.com/damacus/med-tracker/issues/2137)) ([b5f5121](https://github.com/damacus/med-tracker/commit/b5f5121e405f9428c1b6378a4bd25d26b04e80d4))
* **offline:** respect cached dose eligibility ([#2132](https://github.com/damacus/med-tracker/issues/2132)) ([fbf7f52](https://github.com/damacus/med-tracker/commit/fbf7f526cc7a7d7c20d2cd04b58486c481bfc296))
* **search:** distinguish failures and allow retry ([#2133](https://github.com/damacus/med-tracker/issues/2133)) ([0eda8a7](https://github.com/damacus/med-tracker/commit/0eda8a7ce638931b19fc5aaa079c96df85aff4a3))
* **ui:** contain actions and clarify feedback ([#2126](https://github.com/damacus/med-tracker/issues/2126)) ([52eb4c2](https://github.com/damacus/med-tracker/commit/52eb4c20cd3c6f5c2268cf6211799a7ec0cc6272))

## [0.5.26](https://github.com/damacus/med-tracker/compare/v0.5.25...v0.5.26) (2026-09-06)


### Features

* **sync:** accept queued schedule and assignment changes ([#2096](https://github.com/damacus/med-tracker/issues/2096)) ([fad08ef](https://github.com/damacus/med-tracker/commit/fad08ef32ec35c1f7a706695f146a11a77a09642))
* **ui:** personalise mobile shortcuts ([#2097](https://github.com/damacus/med-tracker/issues/2097)) ([8b6f347](https://github.com/damacus/med-tracker/commit/8b6f347721a4089f171eeb56684075ea1fbf4aec))


### Bug Fixes

* **ui:** polish locations and finish medication setup ([#2098](https://github.com/damacus/med-tracker/issues/2098)) ([cd69567](https://github.com/damacus/med-tracker/commit/cd695677b66606cdff6d94283ec44bcc2ea1df48))

## [0.5.25](https://github.com/damacus/med-tracker/compare/v0.5.24...v0.5.25) (2026-09-05)


### Features

* **android:** add Wear connectivity and session isolation ([#2045](https://github.com/damacus/med-tracker/issues/2045)) ([1f32dec](https://github.com/damacus/med-tracker/commit/1f32dec318c1aa0f9628762936744d5fef26c0cd))
* **android:** relocate phone application ([#2041](https://github.com/damacus/med-tracker/issues/2041)) ([f53eaaf](https://github.com/damacus/med-tracker/commit/f53eaafa6f960945f816bfcc16a327c15fa7706b))


### Bug Fixes

* **android:** enforce release security boundaries ([#2042](https://github.com/damacus/med-tracker/issues/2042)) ([833c88f](https://github.com/damacus/med-tracker/commit/833c88f5e28e8a3bb80f7da57199ace27ba096b9))
* **api:** return schedule recurrence rules ([#2089](https://github.com/damacus/med-tracker/issues/2089)) ([7f64501](https://github.com/damacus/med-tracker/commit/7f645010d8eb0da3fa6910c150e2e6e77d88736d))
* **ci:** require every selected suite to pass ([aac4a60](https://github.com/damacus/med-tracker/commit/aac4a60bbd7d7058bc05f61ac27002345f1616e1))
* **doses:** apply historical taper limits ([#2088](https://github.com/damacus/med-tracker/issues/2088)) ([46e2f0b](https://github.com/damacus/med-tracker/commit/46e2f0b24ea494cd2db01b41c6c2b541a09f1c61))
* **doses:** preserve timestamp precision ([#2090](https://github.com/damacus/med-tracker/issues/2090)) ([a48535c](https://github.com/damacus/med-tracker/commit/a48535c84e703298816e95add659e83af867c5a4))
* **doses:** reject future administration times ([#2086](https://github.com/damacus/med-tracker/issues/2086)) ([f77f0c0](https://github.com/damacus/med-tracker/commit/f77f0c028f36a5202a4102d68ec7957c78f01008))
* **schedules:** enforce administration dates ([#2087](https://github.com/damacus/med-tracker/issues/2087)) ([afa7d06](https://github.com/damacus/med-tracker/commit/afa7d06fb39225c50b9c9697fce0ea6b3da09cbb))


### Performance Improvements

* **medication-reviews:** reuse normalized evidence text ([#2092](https://github.com/damacus/med-tracker/issues/2092)) ([448cc39](https://github.com/damacus/med-tracker/commit/448cc3909d5d5477de2a745c28b2171430aa442a))
* **medication-reviews:** reuse prepared label sentences ([#2093](https://github.com/damacus/med-tracker/issues/2093)) ([c349bef](https://github.com/damacus/med-tracker/commit/c349bef7aef2c600b33929f6cbf1caec6724955a))

## [0.5.24](https://github.com/damacus/med-tracker/compare/v0.5.23...v0.5.24) (2026-09-03)


### Features

* **api:** let users choose a household after signing in ([#2049](https://github.com/damacus/med-tracker/issues/2049)) ([e86ff43](https://github.com/damacus/med-tracker/commit/e86ff4300202d7ec25486ec04ebc8d93ec1099c0))
* **dashboard:** apply pause intervals ([#2025](https://github.com/damacus/med-tracker/issues/2025)) ([1642407](https://github.com/damacus/med-tracker/commit/1642407ff893c0a739d64cb8743cf82238b07d89))
* **medications:** reconcile legacy pauses ([#2024](https://github.com/damacus/med-tracker/issues/2024)) ([a4300b1](https://github.com/damacus/med-tracker/commit/a4300b188d6ca07955c2aa4682106c24eaac5833))
* **medications:** record pause lifecycle ([#2023](https://github.com/damacus/med-tracker/issues/2023)) ([c99c403](https://github.com/damacus/med-tracker/commit/c99c40305cbc0bca121fd9fc8382e387de0a8390))
* **medications:** store pause periods ([#2021](https://github.com/damacus/med-tracker/issues/2021)) ([19534bf](https://github.com/damacus/med-tracker/commit/19534bf5d3cfdc25c2b9743bf2e7766c1fb8addb))
* **reminders:** respect medication pauses ([#2036](https://github.com/damacus/med-tracker/issues/2036)) ([1e63106](https://github.com/damacus/med-tracker/commit/1e63106534bf6188d23317419b06427ba40ea236))
* **reports:** add accessible PDF export controls ([3e42661](https://github.com/damacus/med-tracker/commit/3e42661c1db38ef2d79ebeda14eed6edd70fc11b))
* **reports:** add html pdf renderer foundation ([b9c972f](https://github.com/damacus/med-tracker/commit/b9c972f7639d3b00439c150b9911bea060f52f0f))
* **reports:** add shared PDF renderer ([145e43a](https://github.com/damacus/med-tracker/commit/145e43a90c7bf65b686ae9bd0114a493c2e947be))
* **reports:** establish GP health history contract ([545320c](https://github.com/damacus/med-tracker/commit/545320c4b773beebcc2465dfe8793082ccd28ddb))
* **reports:** migrate health history PDF ([b320bc9](https://github.com/damacus/med-tracker/commit/b320bc9ed50178cdae447e7fd5e593cae8e6ab89))
* **reports:** render an appointment-ready health history ([3b085e6](https://github.com/damacus/med-tracker/commit/3b085e685693d1b09c4e6d66c038c38b4acae602))
* **reports:** render medication review PDFs with Phlex ([a50c703](https://github.com/damacus/med-tracker/commit/a50c703914e8341c6f77f5c8293aff50750a154b))
* **reports:** respect medication pauses ([#2038](https://github.com/damacus/med-tracker/issues/2038)) ([a1fda94](https://github.com/damacus/med-tracker/commit/a1fda94f782067969ffa1be1c160027ffe23c736))
* type DoseConstraints with Sorbet ([#2008](https://github.com/damacus/med-tracker/issues/2008)) ([54723ba](https://github.com/damacus/med-tracker/commit/54723ba6a753025442bf4a38ea013831662f3503))


### Bug Fixes

* **reports:** address final PDF review findings ([41a5a79](https://github.com/damacus/med-tracker/commit/41a5a79d3c74aa11ea3a050da540324bc4895f73))
* **reports:** await PDF export completion ([c00fb8b](https://github.com/damacus/med-tracker/commit/c00fb8b5160e498cf58b390a2c3b7248df1238a1))
* **reports:** cancel stale PDF exports ([ff3be71](https://github.com/damacus/med-tracker/commit/ff3be71227845e3c50f74029e9680f29e610af53))
* **reports:** clear PDF renderer quality gates ([f37b59b](https://github.com/damacus/med-tracker/commit/f37b59b07781c2b4628cd99d976d3b4d744c179b))
* **reports:** extract health history PDF notes ([7d7af6c](https://github.com/damacus/med-tracker/commit/7d7af6c16a8b3e78fa6f14ed40bf7f353a19073c))
* **reports:** follow pdf spec comment policy ([5373946](https://github.com/damacus/med-tracker/commit/5373946f78dee1a6bc13d00b478085a083669d10))
* **reports:** harden PDF export diagnostics ([5825abf](https://github.com/damacus/med-tracker/commit/5825abf11ffdf3738b4b115f32a51d9b0aa8d226))
* **reports:** preserve health history PDF metadata ([c83d252](https://github.com/damacus/med-tracker/commit/c83d25254c86dc259d53eab573a6094bc214513c))
* **reports:** preserve PDF failure feedback ([450b8cb](https://github.com/damacus/med-tracker/commit/450b8cbe4cc8406f39e486103cc2c5c3c4d889f3))
* **reports:** prevent PDF layout clipping ([9c6233a](https://github.com/damacus/med-tracker/commit/9c6233ae5f1f864a730f0112c1937574dec21ae6))
* **reports:** recover from GP PDF rendering failures ([b65a415](https://github.com/damacus/med-tracker/commit/b65a41549ad4f5e1f4bda55379a226c69a007ba8))
* **reports:** reject all PDF asset references ([2771f41](https://github.com/damacus/med-tracker/commit/2771f41be6baf6b3adde62f14173a6bbee97376f))
* **reports:** reject CSS import variants ([5475b2e](https://github.com/damacus/med-tracker/commit/5475b2eb7462ea9d93ac1bcb4c5af336e3c605e1))
* **reports:** remove Prawn dependencies ([6a5d9d1](https://github.com/damacus/med-tracker/commit/6a5d9d117bf7c6b923b8f95780990cc20667978d))
* **reports:** verify pdf font embedding ([d4da435](https://github.com/damacus/med-tracker/commit/d4da43525a402ad5bc88f8032cc24f124c409196))

## [0.5.23](https://github.com/damacus/med-tracker/compare/v0.5.22...v0.5.23) (2026-08-30)


### Features

* **api:** generate native API clients ([#1965](https://github.com/damacus/med-tracker/issues/1965)) ([a359034](https://github.com/damacus/med-tracker/commit/a359034d50bb3ca91b939af361a7066fddf4e402))


### Bug Fixes

* **security:** harden controller-generated URLs and attributes ([#1948](https://github.com/damacus/med-tracker/issues/1948)) ([059c190](https://github.com/damacus/med-tracker/commit/059c190f53e00cd8e5f2337c61ce2d2481b3b255))


### Performance Improvements

* Optimize count queries for medication reviews ([#1975](https://github.com/damacus/med-tracker/issues/1975)) ([e077789](https://github.com/damacus/med-tracker/commit/e0777891970e2cb3a18c514d69bb0cdf6a5a013e))

## [0.5.22](https://github.com/damacus/med-tracker/compare/v0.5.21...v0.5.22) (2026-08-18)


### Bug Fixes

* **finder:** compile desktop icon clearance ([7595794](https://github.com/damacus/med-tracker/commit/7595794d06b2ef1b8d669195844ee2d210bd4661))
* **finder:** keep search text clear of icon ([d974c71](https://github.com/damacus/med-tracker/commit/d974c71a40b6203df81e5c70c839f1e24f76a23f))
* **finder:** use stable icon clearance ([4f7c743](https://github.com/damacus/med-tracker/commit/4f7c7435a6e6d3574e9d6f08e6302a049827b39f))
* **profile:** accept usable time zone aliases ([6dd7776](https://github.com/damacus/med-tracker/commit/6dd77769197860e47566ae667769a0ca2efa9c6d))
* **profile:** keep demo flash visible ([113f029](https://github.com/damacus/med-tracker/commit/113f029af351c57bb7609ce336af9dd2ad3c9626))
* **profile:** make notices dismissible ([0342139](https://github.com/damacus/med-tracker/commit/0342139a0bdd0385174ddb93dd5e4c65ceed0fd6))
* **profile:** preserve stored time zone ([6034077](https://github.com/damacus/med-tracker/commit/6034077644e6680fe50f6480f6de24ca17bc5328))
* **profile:** stack demo and two-factor notices ([5e91133](https://github.com/damacus/med-tracker/commit/5e9113385cc3c60af09434a2f768d726c9d4560a))
* **ui:** align destructive confirmations ([f3f7aa6](https://github.com/damacus/med-tracker/commit/f3f7aa6df816a68d92505d23e432ce514a4f8a75))
* **ui:** complete dose and search polish ([fe4a35b](https://github.com/damacus/med-tracker/commit/fe4a35baf55b473548d9b7190f4898bc60b1a3dd))
* **ui:** keep polished states consistent ([f7646d7](https://github.com/damacus/med-tracker/commit/f7646d7fe062fade503e17d44d7c919fbe3a04fc))
* **ui:** polish inconsistent application surfaces ([bdd9faf](https://github.com/damacus/med-tracker/commit/bdd9faf5acad970301d3c758c578d779741fe374))
* **ui:** preserve dialog action widths ([39119fe](https://github.com/damacus/med-tracker/commit/39119fe674e11e986c3e484a75d8cae3670ef8e4))
* **ui:** restore mobile create actions ([da21268](https://github.com/damacus/med-tracker/commit/da21268e53a8268e2b83fe97d132ca6bd975e0e0))

## [0.5.21](https://github.com/damacus/med-tracker/compare/v0.5.20...v0.5.21) (2026-08-18)


### Bug Fixes

* **dashboard:** unify responsive family selector ([#1947](https://github.com/damacus/med-tracker/issues/1947)) ([5a6936b](https://github.com/damacus/med-tracker/commit/5a6936b25f625d1413c2c39580d7fa981d22910d))
* **security:** prevent DOM-based XSS in controllers ([#1942](https://github.com/damacus/med-tracker/issues/1942)) ([9d0678e](https://github.com/damacus/med-tracker/commit/9d0678e92aaea5ffc5962dd4f2f08c79c3e8025a))
* **turbo:** remove stale update templates ([#1931](https://github.com/damacus/med-tracker/issues/1931)) ([3c4af36](https://github.com/damacus/med-tracker/commit/3c4af3672b6a443db22ba38fd1c6d47527afe846))

## [0.5.20](https://github.com/damacus/med-tracker/compare/v0.5.19...v0.5.20) (2026-08-13)


### Bug Fixes

* **api:** reject empty notification updates ([1555f46](https://github.com/damacus/med-tracker/commit/1555f462d53594744b3b5ee6c09f3c151c7daf7e))
* **api:** render missing parameter errors ([357583b](https://github.com/damacus/med-tracker/commit/357583b665abab47d34448b4c301a22cce025898))
* **auth:** retain household context on security pages ([e15cac3](https://github.com/damacus/med-tracker/commit/e15cac3f047c798d831a6006b1af051a3ecaeb01))
* **dashboard:** refresh aggregates after recording a dose ([756c5e3](https://github.com/damacus/med-tracker/commit/756c5e33314dbb854ea33e5fd546fc0ff60ce111))
* **forms:** preserve native validation without error target ([f3f96b4](https://github.com/damacus/med-tracker/commit/f3f96b40c856b218eacfc621f9933b5ae82506d4))
* **forms:** show field-level validation feedback ([8953737](https://github.com/damacus/med-tracker/commit/8953737d01843fdb6391ba47f91d47c51f37f4b9))
* **locations:** hide management controls from members ([7b351a2](https://github.com/damacus/med-tracker/commit/7b351a2ff418766021d29299857c365928d73ba4))
* **medications:** clarify past dose timing ([3b614b8](https://github.com/damacus/med-tracker/commit/3b614b8c6c35d516648038b007980cede9c3f676))
* **people:** open person editor in modal ([2957714](https://github.com/damacus/med-tracker/commit/295771490b68485b8cbcb4d72770b0768114ed67))
* **reports:** explain reversed date ranges ([b17b7a1](https://github.com/damacus/med-tracker/commit/b17b7a14ba0204cde5c8a4de371dd08ddc2f337c))
* **ruby-ui:** avoid dynamic generator loader options ([09bb80e](https://github.com/damacus/med-tracker/commit/09bb80eac672de58b865b8d4d061e082a0f2158f))
* **ruby-ui:** choose a writable generator workspace ([b9ced69](https://github.com/damacus/med-tracker/commit/b9ced695d9d3d1f9f41cb5435bae3460d8faed8f))
* **ruby-ui:** isolate comparison generator side effects ([51eefaa](https://github.com/damacus/med-tracker/commit/51eefaa2e0e0befaab7f8f6f093e6b4c3eeb0f36))
* **ruby-ui:** satisfy comparison spec lint ([6d8e011](https://github.com/damacus/med-tracker/commit/6d8e011e42435d713e45bc788e608a3d4dc624e8))
* **ruby-ui:** use native modal overlays ([8d55a77](https://github.com/damacus/med-tracker/commit/8d55a77f791de099ef59cbae9e510ff8fd4b1a42))
* **schedules:** clean workflow spec style ([0b30eb9](https://github.com/damacus/med-tracker/commit/0b30eb9bd4fcaae6a338ec29de4b1e92f3b169bc))
* **schedules:** make required dates explicit ([63d2281](https://github.com/damacus/med-tracker/commit/63d22818f0fa160420d5113183e473462eeaaa2d))
* **schedules:** render end date server errors ([7711fac](https://github.com/damacus/med-tracker/commit/7711facf68482584b1b07b6361a047f422fadc04))
* **ui:** scope dashboard refreshes to dashboard takes ([9b3cef3](https://github.com/damacus/med-tracker/commit/9b3cef3c8bf780cdefdfacdfe4002295e279eb8d))

## [0.5.19](https://github.com/damacus/med-tracker/compare/v0.5.18...v0.5.19) (2026-08-11)


### Bug Fixes

* **observability:** classify allowlisted export failures ([a79c89b](https://github.com/damacus/med-tracker/commit/a79c89be85aaee5be992fcdc1383fbd59b351faa))
* **observability:** isolate canary trace verification ([f863603](https://github.com/damacus/med-tracker/commit/f863603116b1a9a11051765b0ad57913737f0171))
* **observability:** preserve canary telemetry before exit ([f4f3031](https://github.com/damacus/med-tracker/commit/f4f30310ea07dede5f7f946510f7e13bd267f2f6))
* **observability:** verify exporter and worker paths ([e8b30c3](https://github.com/damacus/med-tracker/commit/e8b30c3135a36abb05746d25c997e17600075c44))
* **seeds:** preserve local audit verification evidence ([#1821](https://github.com/damacus/med-tracker/issues/1821)) ([195c157](https://github.com/damacus/med-tracker/commit/195c15705985d275ebe937a1c6ef31c8c51d1e78))
* **stock:** correct threshold forecast boundaries ([#1822](https://github.com/damacus/med-tracker/issues/1822)) ([6aa42f0](https://github.com/damacus/med-tracker/commit/6aa42f0ea3c34f8fd3bdf03f97ccc125fe127eed))

## [0.5.18](https://github.com/damacus/med-tracker/compare/v0.5.17...v0.5.18) (2026-08-10)


### Features

* **canary:** add guarded weekly demo reset ([#1781](https://github.com/damacus/med-tracker/issues/1781)) ([94177a5](https://github.com/damacus/med-tracker/commit/94177a5518715647ea0b78498e20a6da686f091a))
* **dmd:** support trade family continuity ([#1758](https://github.com/damacus/med-tracker/issues/1758)) ([df00512](https://github.com/damacus/med-tracker/commit/df005120b12bfb1e68f95cb9300b62a7ccf3f2fc))
* **jobs:** use fiber workers ([#1783](https://github.com/damacus/med-tracker/issues/1783)) ([32e1be9](https://github.com/damacus/med-tracker/commit/32e1be994c4e5ae4690b859d9bc22e729aae8cf2))
* **observability:** standardize tracing and logging ([3e4dfd1](https://github.com/damacus/med-tracker/commit/3e4dfd109cda155ff2e5056648291f8d61d1493a))
* **storage:** support portable production backends ([#1782](https://github.com/damacus/med-tracker/issues/1782)) ([f1accf6](https://github.com/damacus/med-tracker/commit/f1accf6b8222aa485193584d4339a3a082c845ae))


### Bug Fixes

* **canary:** load demo baseline without superuser ([#1796](https://github.com/damacus/med-tracker/issues/1796)) ([8a31fbb](https://github.com/damacus/med-tracker/commit/8a31fbb1775e8e4b3532e972e3160910864a0f24))
* **canary:** reset isolated S3 storage ([#1785](https://github.com/damacus/med-tracker/issues/1785)) ([b96aa9b](https://github.com/damacus/med-tracker/commit/b96aa9bf90664da1fe0914b380b109148050426c))
* **dev:** decouple Serena from application bundle ([#1817](https://github.com/damacus/med-tracker/issues/1817)) ([cf04abd](https://github.com/damacus/med-tracker/commit/cf04abd356591c669dd11eafd7e650959b08508b))
* **medications:** preserve search results ([#1759](https://github.com/damacus/med-tracker/issues/1759)) ([02af04b](https://github.com/damacus/med-tracker/commit/02af04bf66e0079440637e015faaaa5473a1b33f))
* **nhs-dmd:** restore live import progress ([#1784](https://github.com/damacus/med-tracker/issues/1784)) ([f9aa1a7](https://github.com/damacus/med-tracker/commit/f9aa1a79093bc8ea8dca34f1c89e3f4a1a0e768e))
* **notifications:** trace missed doses ([#1764](https://github.com/damacus/med-tracker/issues/1764)) ([71e8c87](https://github.com/damacus/med-tracker/commit/71e8c8707343694f5b6812212915c4528e0d414f))
* **observability:** export labelled pool metrics ([436c992](https://github.com/damacus/med-tracker/commit/436c992c58d1bc7c9a569121f6a180bbb9bc938b))
* **observability:** harden pool metric collection ([318f193](https://github.com/damacus/med-tracker/commit/318f1935fc6b0ae7aefe52c92b0688d691f5324e))
* **observability:** preserve pod trace correlation ([#1815](https://github.com/damacus/med-tracker/issues/1815)) ([0e33beb](https://github.com/damacus/med-tracker/commit/0e33bebc3f89ad2d4e38abde96d9e917e1a1eb6d))
* **observability:** propagate request trace context ([7fbaaae](https://github.com/damacus/med-tracker/commit/7fbaaae59ede03d0d6cb8dbe10fa0b23c75952ac))
* **observability:** resolve live database pools ([80e6e1a](https://github.com/damacus/med-tracker/commit/80e6e1ad48566e88bfeee62447683e24bc7f7b1b))
* **queue:** allow asynchronous Puma supervision ([d083333](https://github.com/damacus/med-tracker/commit/d0833339879b05d772662dffdebd63895e9bc0d5))
* **reminders:** clean overlap scheduler style ([cf36ddc](https://github.com/damacus/med-tracker/commit/cf36ddc68308ac0743292c8c138a2d5e7b8a2d2a))
* **reminders:** guard due notification occurrences ([3e723b5](https://github.com/damacus/med-tracker/commit/3e723b5989452a58b2d93409153f8338e38b7964))
* **reminders:** preserve legacy retry occurrence ([9454597](https://github.com/damacus/med-tracker/commit/94545978da33a6e2eecdaccb94fa149ce7009379))
* **reminders:** prevent overlapping due jobs ([d5d6c82](https://github.com/damacus/med-tracker/commit/d5d6c822f7af758ce2bf453c91f585db5cf206f9))
* **test:** support Playwright browser revision ([679430c](https://github.com/damacus/med-tracker/commit/679430cd0040d25ee1c7b064f64f0ede321de9ef))

## [0.5.17](https://github.com/damacus/med-tracker/compare/v0.5.16...v0.5.17) (2026-07-29)


### Features

* **medications:** add context-aware launcher ([#1753](https://github.com/damacus/med-tracker/issues/1753)) ([7c9f318](https://github.com/damacus/med-tracker/commit/7c9f31866939254e6ccc8b7f23e4474d8b7bcd90))


### Bug Fixes

* **api:** preserve idempotent response etags ([#1752](https://github.com/damacus/med-tracker/issues/1752)) ([73a1499](https://github.com/damacus/med-tracker/commit/73a14994ff0fc8dda6fdb33fccb705ea0695ed04))
* **api:** serialize idempotent mutations ([#1750](https://github.com/damacus/med-tracker/issues/1750)) ([44a0ef6](https://github.com/damacus/med-tracker/commit/44a0ef6b53b58cb7b078bcc15c9c161ea0366298))
* **dmd:** accept current release archive ([#1756](https://github.com/damacus/med-tracker/issues/1756)) ([9c0f123](https://github.com/damacus/med-tracker/commit/9c0f123fac3865fd6ed5e66d9874d10f2f77bc61))

## [0.5.16](https://github.com/damacus/med-tracker/compare/v0.5.15...v0.5.16) (2026-07-28)


### Features

* **dashboard:** add layout experiments ([#1710](https://github.com/damacus/med-tracker/issues/1710)) ([a25099d](https://github.com/damacus/med-tracker/commit/a25099d4cd977d0dae17a5b79ec9acc0ec262e41))
* **inventory:** add bulk stock amendments ([#1715](https://github.com/damacus/med-tracker/issues/1715)) ([6f10a7d](https://github.com/damacus/med-tracker/commit/6f10a7dcf170abe657a204a059d6c484b0d30116))
* **notifications:** alert managers to missed doses ([#1746](https://github.com/damacus/med-tracker/issues/1746)) ([503f47a](https://github.com/damacus/med-tracker/commit/503f47aa4b63129f28c5bab8cafdf9ed3dc81ea9))
* **sync:** Make medication take sync idempotent ([#1744](https://github.com/damacus/med-tracker/issues/1744)) ([f19ec00](https://github.com/damacus/med-tracker/commit/f19ec001b49bdd51fb81523436af1cacc79720a9))


### Bug Fixes

* **admin:** clarify household and system roles ([#1708](https://github.com/damacus/med-tracker/issues/1708)) ([2dfeebe](https://github.com/damacus/med-tracker/commit/2dfeebe0cc4b26fda7b2494883b6a7721ee78064))


### Performance Improvements

* **dashboard:** preload medication supply associations ([#1716](https://github.com/damacus/med-tracker/issues/1716)) ([87685c7](https://github.com/damacus/med-tracker/commit/87685c74348b380da571f64a1f4e7fd1fc81c619))

## [0.5.15](https://github.com/damacus/med-tracker/compare/v0.5.14...v0.5.15) (2026-07-17)


### Bug Fixes

* **audit:** repair incomplete ledger upgrades ([#1702](https://github.com/damacus/med-tracker/issues/1702)) ([308f01a](https://github.com/damacus/med-tracker/commit/308f01ae3ec63e0f14524d3e3bd7cae9b98fdb15))
* **ci:** stabilize Lighthouse score gate ([fc48a35](https://github.com/damacus/med-tracker/commit/fc48a356f8ef79b1e0caea66093918d63e5a438f))
* **database:** restore RLS on schema load ([a1b6cb8](https://github.com/damacus/med-tracker/commit/a1b6cb8432cb4607e78513a96cc9d1977cc02433))

## [0.5.14](https://github.com/damacus/med-tracker/compare/v0.5.13...v0.5.14) (2026-07-16)


### Bug Fixes

* **ci:** harden Task setup ([#1697](https://github.com/damacus/med-tracker/issues/1697)) ([e356542](https://github.com/damacus/med-tracker/commit/e3565420037de7ac2fa1e6673b63a1aedb23a7ee))
* **database:** separate runtime database logins ([#1688](https://github.com/damacus/med-tracker/issues/1688)) ([2e59da8](https://github.com/damacus/med-tracker/commit/2e59da875ced2cfc797089054cd55f3961df1369))
* **households:** serialize purge cutoff ([#1696](https://github.com/damacus/med-tracker/issues/1696)) ([643ffb6](https://github.com/damacus/med-tracker/commit/643ffb6ea6a3c2f3adb06b9edaa1abc7d9bb2f97))


### Reverts

* **database:** restore shared login ([#1695](https://github.com/damacus/med-tracker/issues/1695)) ([0ca925a](https://github.com/damacus/med-tracker/commit/0ca925a0199c3f9806d9241a268c34dda1c389da))

## [0.5.13](https://github.com/damacus/med-tracker/compare/v0.5.12...v0.5.13) (2026-07-14)


### Bug Fixes

* **migrations:** validate FKs before RLS restore ([65a1957](https://github.com/damacus/med-tracker/commit/65a19570527c7d54788b8abdbf09b1ccde8a80a4))

## [0.5.12](https://github.com/damacus/med-tracker/compare/v0.5.11...v0.5.12) (2026-07-14)


### Features

* **admin:** list ambiguous access grants ([#1682](https://github.com/damacus/med-tracker/issues/1682)) ([a46d83a](https://github.com/damacus/med-tracker/commit/a46d83ac30a41012925096cb69056ba3b9335576))


### Bug Fixes

* **ci:** pass container image reference ([#1681](https://github.com/damacus/med-tracker/issues/1681)) ([7617fb1](https://github.com/damacus/med-tracker/commit/7617fb15c00e5fbe38529fdab27aad084b6280f9))
* **migrations:** relax forced RLS for carer ownership backfill ([#1684](https://github.com/damacus/med-tracker/issues/1684)) ([fddb494](https://github.com/damacus/med-tracker/commit/fddb49466628cd82bfd79af1c17b6bc7a24bb072))

## [0.5.11](https://github.com/damacus/med-tracker/compare/v0.5.10...v0.5.11) (2026-07-14)


### Features

* **barcodes:** add deterministic resolution contract ([#1590](https://github.com/damacus/med-tracker/issues/1590)) ([e5298be](https://github.com/damacus/med-tracker/commit/e5298bea1cd1f2135f0d331abd3b1c01f6cb5470))
* **care:** centralize delegation workflows ([#1623](https://github.com/damacus/med-tracker/issues/1623)) ([e9312f4](https://github.com/damacus/med-tracker/commit/e9312f4ac71d64295be7c63df460692da9ab970a))
* **care:** enforce household relationships ([#1617](https://github.com/damacus/med-tracker/issues/1617)) ([d1b17e2](https://github.com/damacus/med-tracker/commit/d1b17e29a58ef04b8574ab1f5e1f7c3b2234c385))
* **medication-finder:** filter results by strength ([#1584](https://github.com/damacus/med-tracker/issues/1584)) ([3e02d4f](https://github.com/damacus/med-tracker/commit/3e02d4fcb64a8d15a0140b9feff83f671fb13844))
* **medication-reviews:** add evidence-backed review workflow ([c32680a](https://github.com/damacus/med-tracker/commit/c32680ad180c471fab32df60a5351932c24bd452))
* **medication-reviews:** add targeted public label fixtures ([25faa68](https://github.com/damacus/med-tracker/commit/25faa689e3077384cc28f8cf9e8536258f6d2bc3))
* **medication-reviews:** automate public label detection ([535c15c](https://github.com/damacus/med-tracker/commit/535c15c4510efa0bae820d7cee9c38001e97fea8))
* **medication-reviews:** detect explicit label interactions ([d5881f1](https://github.com/damacus/med-tracker/commit/d5881f17036a6a794079dbeefe006a3e7ee85625))
* **medicine-reviews:** simplify interaction review ([314ac9f](https://github.com/damacus/med-tracker/commit/314ac9f55185da2b31d8d88a4fe47839a8f1c1a1))
* **observability:** export database pool metrics ([#1591](https://github.com/damacus/med-tracker/issues/1591)) ([938c5b3](https://github.com/damacus/med-tracker/commit/938c5b33ce8198b219db41929288f28f689c5ac8))
* **operations:** add hosted restore rehearsal gate ([472aa13](https://github.com/damacus/med-tracker/commit/472aa1349a6e159d0531d46432acdaf72dbec9eb))
* **security:** enforce hosted household lifecycle ([3e7a3aa](https://github.com/damacus/med-tracker/commit/3e7a3aae1779c43bd639d236f7c2467f03c84363))


### Bug Fixes

* **a11y:** standardize icon-only controls ([#1600](https://github.com/damacus/med-tracker/issues/1600)) ([d86ad96](https://github.com/damacus/med-tracker/commit/d86ad962645b85727b5a4bac0cd0fee160595db7))
* **administration:** preserve dose history ([#1615](https://github.com/damacus/med-tracker/issues/1615)) ([ec13c21](https://github.com/damacus/med-tracker/commit/ec13c2195859fa8a571e2f1b6a176e817c0e2bd4))
* **admin:** restore large user pagination ([#1594](https://github.com/damacus/med-tracker/issues/1594)) ([4d6e1b9](https://github.com/damacus/med-tracker/commit/4d6e1b9cb05ad729eee6634e62cf88b892226b09))
* **api:** make mobile sync authoritative ([#1616](https://github.com/damacus/med-tracker/issues/1616)) ([98d18ba](https://github.com/damacus/med-tracker/commit/98d18bacf91c99007c5d65ef839c7f8fd8b59e6e))
* **auth:** audit passkey verification ([#1595](https://github.com/damacus/med-tracker/issues/1595)) ([595a1dc](https://github.com/damacus/med-tracker/commit/595a1dcb98ecfa0131a3afa0c714d8021b038efa))
* **auth:** revoke API credentials on deactivation ([#1603](https://github.com/damacus/med-tracker/issues/1603)) ([70722a2](https://github.com/damacus/med-tracker/commit/70722a2811a828f75147ebbcbf85c91298b2f56b))
* **ci:** support fresh database schema loading ([b2b03dc](https://github.com/damacus/med-tracker/commit/b2b03dc3906b27c1cc51d57ee5e256ba86693aea))
* **client-tools:** align sync requests with Rails ([198cedf](https://github.com/damacus/med-tracker/commit/198cedfba42db0558a5f91549eb1e1742728b98e))
* **client-tools:** encode sync cursor query ([15bbbad](https://github.com/damacus/med-tracker/commit/15bbbade06b3aff31c861d978d750b050b0500f3))
* **i18n:** complete medication review translations ([#1588](https://github.com/damacus/med-tracker/issues/1588)) ([dd2f95b](https://github.com/damacus/med-tracker/commit/dd2f95b9cb6fd8be254f7ac9c94c260d646195d6))
* **i18n:** restore locale tree parity ([#1589](https://github.com/damacus/med-tracker/issues/1589)) ([3341681](https://github.com/damacus/med-tracker/commit/3341681130cbed65d86b8d9aa673bfd567dae60e))
* **i18n:** translate validation messages ([#1581](https://github.com/damacus/med-tracker/issues/1581)) ([27ffd44](https://github.com/damacus/med-tracker/commit/27ffd44f0cb0510d127382cca298343affd48947))
* **medication-lookup:** reframe interactions as review prompts ([faea7e9](https://github.com/damacus/med-tracker/commit/faea7e9f3b01fe9933f6d777439013ffef2d1fb9))
* **medication-reviews:** avoid migration version collision ([77d773c](https://github.com/damacus/med-tracker/commit/77d773cc500c8747fd4338387cbac738309a02b0))
* **medication-reviews:** suppress no-action label evidence ([4f036fb](https://github.com/damacus/med-tracker/commit/4f036fba88519c3e98b2c92d471337c6a237d59a))
* **migrations:** backfill portable ids ([#1678](https://github.com/damacus/med-tracker/issues/1678)) ([b81cea9](https://github.com/damacus/med-tracker/commit/b81cea9eebb99679f9b07d04c5bce36649d69622))
* **observability:** trace background jobs ([#1583](https://github.com/damacus/med-tracker/issues/1583)) ([8ef1790](https://github.com/damacus/med-tracker/commit/8ef1790b19512c369c1998d3f06b34e110d9590f))
* **operations:** close restore rehearsal integrity gaps ([2fd47cd](https://github.com/damacus/med-tracker/commit/2fd47cd31f4db5ba781e7a63e818d37e19a765c7))
* **operations:** harden hosted restore rehearsal gate ([100660b](https://github.com/damacus/med-tracker/commit/100660bb7a87acf65730308ba13afd5c4aa83c08))
* **people:** enforce dependent capacity ([#1592](https://github.com/damacus/med-tracker/issues/1592)) ([e293ff4](https://github.com/damacus/med-tracker/commit/e293ff4005bea24b71e05ddb9a5dfdc6569a203e))
* **people:** validate age transitions ([#1593](https://github.com/damacus/med-tracker/issues/1593)) ([4222c27](https://github.com/damacus/med-tracker/commit/4222c2792bb45c1b1b1b0ff8b27b18c7d4bba75f))
* **runtime:** complete Ruby 4.0.6 upgrade ([0cd0659](https://github.com/damacus/med-tracker/commit/0cd06592f750eb5ec6d60e94694e054c0496b08c))
* **security:** audit membership creation ([674594f](https://github.com/damacus/med-tracker/commit/674594f2766c70921a00cd353d1dbd6a39a0b89f))
* **security:** close access invalidation gaps ([7746abc](https://github.com/damacus/med-tracker/commit/7746abc58513df7d97f158d922a0e696af2f9dad))
* **security:** close hosted export race gaps ([3935cdb](https://github.com/damacus/med-tracker/commit/3935cdb95f612131fd41eb2f9f05c7e86932b902))
* **security:** close hosted lifecycle operational gaps ([c5c03d4](https://github.com/damacus/med-tracker/commit/c5c03d4f1eb4cb5780feccba0fc4e7ff7d056922))
* **security:** close hosted lifecycle release blockers ([cfc98e6](https://github.com/damacus/med-tracker/commit/cfc98e6669472a3a65ad94c42e8abdfe72bb3f4b))
* **security:** close hosted lifecycle review gaps ([ccc343c](https://github.com/damacus/med-tracker/commit/ccc343c9433220346d41e75178c09f6d9c774cf9))
* **security:** close invitation and support expiry gaps ([b653903](https://github.com/damacus/med-tracker/commit/b653903a2c4228f5ba2eea4d5244079c7e8b90da))
* **security:** invalidate credentials on access changes ([e11872a](https://github.com/damacus/med-tracker/commit/e11872a90d08d475333cc98c7b58d9faafc6854f))
* **security:** make grant revocation idempotent ([44ce434](https://github.com/damacus/med-tracker/commit/44ce4343f54543c76bc651f6398395226d7ae5c5))
* **security:** preserve access invalidation after rebase ([0ddd192](https://github.com/damacus/med-tracker/commit/0ddd1926465fc57087fdc1644b4fd6137ce36807))
* **security:** serialize support access creation ([9e273a8](https://github.com/damacus/med-tracker/commit/9e273a87e4b57e95a6cf197b937e3e820f8ebcc0))


### Performance Improvements

* cache medication review evidence matching ([6c9679d](https://github.com/damacus/med-tracker/commit/6c9679def504413eec6b0f48dda7a1e67cbc6d77))

## [0.5.10](https://github.com/damacus/med-tracker/compare/v0.5.9...v0.5.10) (2026-07-11)


### Features

* **fhir:** add SMART third-party authorization ([#1580](https://github.com/damacus/med-tracker/issues/1580)) ([bcce4de](https://github.com/damacus/med-tracker/commit/bcce4de15f3d6220362714f23a42ca6e6296ab1a))


### Bug Fixes

* **dev:** install health-check client ([#1575](https://github.com/damacus/med-tracker/issues/1575)) ([630996a](https://github.com/damacus/med-tracker/commit/630996a58fef465e4208c60ccee926bac57a625d))
* **dev:** isolate Docker test preflight by worktree ([#1576](https://github.com/damacus/med-tracker/issues/1576)) ([5813e56](https://github.com/damacus/med-tracker/commit/5813e5623d8f317b448d84fd73d8543b03d1d73e))


### Performance Improvements

* **profile:** keep queries outside view rendering ([#1579](https://github.com/damacus/med-tracker/issues/1579)) ([d4f1fd5](https://github.com/damacus/med-tracker/commit/d4f1fd50803708b055984fea68dd5198d759e260))

## [0.5.9](https://github.com/damacus/med-tracker/compare/v0.5.8...v0.5.9) (2026-07-10)


### Features

* **audit:** add tamper-evident ledger ([#1555](https://github.com/damacus/med-tracker/issues/1555)) ([e9b38ed](https://github.com/damacus/med-tracker/commit/e9b38ed5243a40210f8ae8e012ce2a62b61860c6))
* **audit:** capture forensic request context ([#1552](https://github.com/damacus/med-tracker/issues/1552)) ([ee9809b](https://github.com/damacus/med-tracker/commit/ee9809bc17054bd75d735613de8d43c7d045a80e))
* **audit:** export evidence to object lock ([#1558](https://github.com/damacus/med-tracker/issues/1558)) ([082d592](https://github.com/damacus/med-tracker/commit/082d59265668f98f968c80f78c0dc4a57ca5c31e))
* **audit:** verify and export evidence ([#1562](https://github.com/damacus/med-tracker/issues/1562)) ([d5bf0e8](https://github.com/damacus/med-tracker/commit/d5bf0e8068b6585ddcad987f47cdf400a1efd3c0))
* **client-tools:** add rust cli and mcp workspace ([#1536](https://github.com/damacus/med-tracker/issues/1536)) ([63c49aa](https://github.com/damacus/med-tracker/commit/63c49aac8c51e8f7e70fd05ca5904d277573134a))
* **mcp:** add read-only agent context ([#1514](https://github.com/damacus/med-tracker/issues/1514)) ([3dc0be7](https://github.com/damacus/med-tracker/commit/3dc0be7e242c8f384110c06b4396204985a984e3))
* **storage:** enforce durable production uploads ([#1569](https://github.com/damacus/med-tracker/issues/1569)) ([a358fc4](https://github.com/damacus/med-tracker/commit/a358fc451f3b8127302ce817c3386a1d5a72ae2a))


### Bug Fixes

* **API:** Harden API sync, exports, and session handling ([#1513](https://github.com/damacus/med-tracker/issues/1513)) ([646ae64](https://github.com/damacus/med-tracker/commit/646ae6467e133c54580149b0a612853e9de2b189))
* **auth:** silence background passkey failures ([#1559](https://github.com/damacus/med-tracker/issues/1559)) ([6f0c28b](https://github.com/damacus/med-tracker/commit/6f0c28b1ea5bbb9b583e508ab62b3ef77cb56e04))
* **build:** provide asset compilation URL ([#1566](https://github.com/damacus/med-tracker/issues/1566)) ([bb31561](https://github.com/damacus/med-tracker/commit/bb31561fd66ab928e933a38cf2f1714ea64c73f6))
* **deploy:** separate migrations from seeds ([#1568](https://github.com/damacus/med-tracker/issues/1568)) ([b1000b9](https://github.com/damacus/med-tracker/commit/b1000b9bcb6a6e528935bf531cbd882c4ad852f6))
* **exports:** audit downloads and prevent caching ([#1556](https://github.com/damacus/med-tracker/issues/1556)) ([31e9890](https://github.com/damacus/med-tracker/commit/31e9890bbd93aa9b845b6df482c547677605ebda))
* **medications:** restore mobile wizard layout ([#1554](https://github.com/damacus/med-tracker/issues/1554)) ([3927f7b](https://github.com/damacus/med-tracker/commit/3927f7bc69780c0e03df7df1ba30c2e443710c33))
* **security:** harden auth, imports, and reports ([28e5c3a](https://github.com/damacus/med-tracker/commit/28e5c3ab54af2a624437a132e61bb7ef3d0a5b03))
* **security:** harden delegated medication boundaries ([54633e2](https://github.com/damacus/med-tracker/commit/54633e2cb52ad0ce24f2bb18ee9761cec877f775))
* **security:** harden push, throttles, and hosts ([e04a0cf](https://github.com/damacus/med-tracker/commit/e04a0cff55d85fc8796cb1fc46c1a5085f3025df))
* **security:** tighten delegated medication access ([f6d7014](https://github.com/damacus/med-tracker/commit/f6d7014c00ef10113b36e59df7bd91b8e74348c4))
* **tooling:** align runtimes and serialize checks ([#1553](https://github.com/damacus/med-tracker/issues/1553)) ([1e804d3](https://github.com/damacus/med-tracker/commit/1e804d379dc749a388c85c372a918afa5e199698))


### Performance Improvements

* reuse health history events ([#1543](https://github.com/damacus/med-tracker/issues/1543)) ([209b75e](https://github.com/damacus/med-tracker/commit/209b75e293a0b3e7707cb6908bf943d7dcd7740e))

## [0.5.8](https://github.com/damacus/med-tracker/compare/v0.5.7...v0.5.8) (2026-07-07)


### Features

* **api:** add portable mobile data export and import ([#1479](https://github.com/damacus/med-tracker/issues/1479)) ([32716af](https://github.com/damacus/med-tracker/commit/32716af0dfc672b975aa4352bfa8366e46989601))


### Bug Fixes

* **notifications:** harden browser push test flow ([#1473](https://github.com/damacus/med-tracker/issues/1473)) ([274a955](https://github.com/damacus/med-tracker/commit/274a9559bab3d10cfae85e1bbb534b50b9b67483))
* **observability:** disable test trace exporting ([#1471](https://github.com/damacus/med-tracker/issues/1471)) ([3b5f1a6](https://github.com/damacus/med-tracker/commit/3b5f1a6153ff5ab574a257709bdbfba5950a7e54))
* **workflows:** keep modal cancels on origin page ([#1478](https://github.com/damacus/med-tracker/issues/1478)) ([51793ed](https://github.com/damacus/med-tracker/commit/51793edb69ceeec9bf1e83f102e8873d040ff075))


### Performance Improvements

* ⚡ Bolt: Optimize API pagination count query ([#1483](https://github.com/damacus/med-tracker/issues/1483)) ([f0053ef](https://github.com/damacus/med-tracker/commit/f0053ef78022473b0de85a1d2a1595bcb36bfcc4))
* ⚡ Bolt: Use insert_all! for medication links to resolve N+1 ([#1500](https://github.com/damacus/med-tracker/issues/1500)) ([c80808f](https://github.com/damacus/med-tracker/commit/c80808f4f0f6e8234564e9c1b15f1f92d3618da0))
* Group timing insight take matching ([#1511](https://github.com/damacus/med-tracker/issues/1511)) ([60aeb47](https://github.com/damacus/med-tracker/commit/60aeb47be55aa0083721f72e6ca5652efb454c75))

## [0.5.7](https://github.com/damacus/med-tracker/compare/v0.5.6...v0.5.7) (2026-07-03)


### Features

* **api:** add v1 write endpoints ([#1449](https://github.com/damacus/med-tracker/issues/1449)) ([0a1f34a](https://github.com/damacus/med-tracker/commit/0a1f34a872cde2d214203c6561acc82fb0da187a))
* **inventory:** capture medicine order details ([#1470](https://github.com/damacus/med-tracker/issues/1470)) ([9df2f34](https://github.com/damacus/med-tracker/commit/9df2f34bd9f96bfe8c1e20f1311f0cc9b64eebe7))
* **lookup:** configure medicine sources and endpoints ([#1454](https://github.com/damacus/med-tracker/issues/1454)) ([a15ecf9](https://github.com/damacus/med-tracker/commit/a15ecf9b8d8219c0b7c36f8388186539c2582436))
* **lookup:** filter finder results by form ([#1461](https://github.com/damacus/med-tracker/issues/1461)) ([01d654e](https://github.com/damacus/med-tracker/commit/01d654e6fb5cb32880a73f236acd28f17cf34897))
* **lookup:** rate limit finder searches ([#1459](https://github.com/damacus/med-tracker/issues/1459)) ([0365b20](https://github.com/damacus/med-tracker/commit/0365b200246c9da6a97984c5229cbc88509ff6e7))
* **lookup:** show external medicine details ([#1462](https://github.com/damacus/med-tracker/issues/1462)) ([3b81395](https://github.com/damacus/med-tracker/commit/3b81395b7072aa875a5557f43679a68483cbadf2))
* **lookup:** show SPC links in finder results ([#1457](https://github.com/damacus/med-tracker/issues/1457)) ([1a38856](https://github.com/damacus/med-tracker/commit/1a38856fd92dd163957bfbaad28c0ce56a716289))
* **mailers:** migrate emails to Phlex templates ([#1450](https://github.com/damacus/med-tracker/issues/1450)) ([5c5c880](https://github.com/damacus/med-tracker/commit/5c5c8806194f0d5011779cded2d4a208ec98aacd))
* **medication-takes:** define dose source boundary ([#1446](https://github.com/damacus/med-tracker/issues/1446)) ([85ea11f](https://github.com/damacus/med-tracker/commit/85ea11fbf1ec639bca11075b299d77b2c0e4e97e))
* **medications:** show lookup interaction warnings ([#1452](https://github.com/damacus/med-tracker/issues/1452)) ([a98a245](https://github.com/damacus/med-tracker/commit/a98a245fe73394603e3985417bb902d2a01ff745))
* **notifications:** deliver native push notifications ([#1447](https://github.com/damacus/med-tracker/issues/1447)) ([410fe7f](https://github.com/damacus/med-tracker/commit/410fe7f30683ba44616ae73d26a89d7fd2496a66))
* **notifications:** send missed-dose and low-stock pushes ([#1444](https://github.com/damacus/med-tracker/issues/1444)) ([a7c848e](https://github.com/damacus/med-tracker/commit/a7c848e0a81ce11029a0aa1db9f871c91078f7a4))
* **observability:** configure production trace sampling ([#1460](https://github.com/damacus/med-tracker/issues/1460)) ([fd42389](https://github.com/damacus/med-tracker/commit/fd42389c13a6febc154aa0b53a33832832960dc2))
* **observability:** emit medication take metrics ([#1437](https://github.com/damacus/med-tracker/issues/1437)) ([95e7e1b](https://github.com/damacus/med-tracker/commit/95e7e1b7ca8be4145769218516381d4406faebef))
* **performance:** add Vernier dashboard profiling ([#1464](https://github.com/damacus/med-tracker/issues/1464)) ([65e0ece](https://github.com/damacus/med-tracker/commit/65e0ecee0323a30ec708695074a4eb4fab156dc5))
* **person:** add carer assignment commands ([#1433](https://github.com/damacus/med-tracker/issues/1433)) ([25edfcd](https://github.com/damacus/med-tracker/commit/25edfcd7cce4556bd8d77675174ec4344dfe2c0c))
* **profile:** add account time zone preference ([#1463](https://github.com/damacus/med-tracker/issues/1463)) ([da1300e](https://github.com/damacus/med-tracker/commit/da1300ec17d6a37ce36ebea261427f38fcc50779))
* **reports:** add health history export ([#1443](https://github.com/damacus/med-tracker/issues/1443)) ([a152c7c](https://github.com/damacus/med-tracker/commit/a152c7c173c99e744ec386e176dba9ccfa8acc7a))
* **schedules:** expose dose availability state ([#1435](https://github.com/damacus/med-tracker/issues/1435)) ([ee9954c](https://github.com/damacus/med-tracker/commit/ee9954cc5eb70768e691f3b77ff6b5f9c0599c83))


### Bug Fixes

* **lookup:** fall back when primary search fails ([#1456](https://github.com/damacus/med-tracker/issues/1456)) ([c94e3c4](https://github.com/damacus/med-tracker/commit/c94e3c4a2e8b13220d32022bdb65a47b621fbe17))
* **medications:** aggregate overlapping dose limits ([#1453](https://github.com/damacus/med-tracker/issues/1453)) ([b7c5725](https://github.com/damacus/med-tracker/commit/b7c5725929e8f0cdadca6cae7159b6faa8730a94))
* **notifications:** honor low-stock preferences ([#1442](https://github.com/damacus/med-tracker/issues/1442)) ([68d3417](https://github.com/damacus/med-tracker/commit/68d34175f417b56089c752f6a0715de12eda7b30))
* **observability:** record request and job exceptions ([#1466](https://github.com/damacus/med-tracker/issues/1466)) ([e3ab2b7](https://github.com/damacus/med-tracker/commit/e3ab2b743f8de52140e9152b1c83d3a11a476a4c))
* **people:** route add medication through chooser ([#1436](https://github.com/damacus/med-tracker/issues/1436)) ([bac168f](https://github.com/damacus/med-tracker/commit/bac168f50da44e1a5b68a12184ab0b34825347e9))
* **ui:** align workflow controls with M3 links ([#1439](https://github.com/damacus/med-tracker/issues/1439)) ([7d8411d](https://github.com/damacus/med-tracker/commit/7d8411d22659b0a68292d364b405df42784ad469))
* **ui:** retire legacy modal and schedules table primitives ([#1430](https://github.com/damacus/med-tracker/issues/1430)) ([15946da](https://github.com/damacus/med-tracker/commit/15946daf297d20411a806a783677787780abef28))


### Performance Improvements

* **admin:** preload user list row associations ([#1458](https://github.com/damacus/med-tracker/issues/1458)) ([542bc46](https://github.com/damacus/med-tracker/commit/542bc466592586e7060ff354b2c360708aa7f16d))

## [0.5.6](https://github.com/damacus/med-tracker/compare/v0.5.5...v0.5.6) (2026-07-02)


### Bug Fixes

* **admin:** use searchable audit filters ([#1429](https://github.com/damacus/med-tracker/issues/1429)) ([0cbc3ae](https://github.com/damacus/med-tracker/commit/0cbc3aee24323aa1ae23c8d03ade033c01e59a0d))
* **dashboard:** stabilize mobile stock meters ([#1421](https://github.com/damacus/med-tracker/issues/1421)) ([d8e20ae](https://github.com/damacus/med-tracker/commit/d8e20ae3ac210bea83a4708d2916397456dfb600))
* **ui:** add selectable option cards ([#1428](https://github.com/damacus/med-tracker/issues/1428)) ([c6cdd91](https://github.com/damacus/med-tracker/commit/c6cdd91a467a8af0114f37811335ac8b5e20a9c7))
* **ui:** standardize select controls ([#1426](https://github.com/damacus/med-tracker/issues/1426)) ([68c3b9c](https://github.com/damacus/med-tracker/commit/68c3b9cecf01230d2d2003f37eb36823933f0c20))

## [0.5.5](https://github.com/damacus/med-tracker/compare/v0.5.4...v0.5.5) (2026-07-01)


### Features

* **admin:** manage system access and household names ([#1419](https://github.com/damacus/med-tracker/issues/1419)) ([dad4c51](https://github.com/damacus/med-tracker/commit/dad4c51629d9aef24d5835c3d1353796fcc43371))

## [0.5.4](https://github.com/damacus/med-tracker/compare/v0.5.3...v0.5.4) (2026-07-01)


### Bug Fixes

* **dashboard:** focus metrics on actionable doses ([#1417](https://github.com/damacus/med-tracker/issues/1417)) ([8ae4f91](https://github.com/damacus/med-tracker/commit/8ae4f91ec7cf36f7a7555a9a1baefde06a5cf0f9))
* **dev:** seed household memberships for fixture users ([#1415](https://github.com/damacus/med-tracker/issues/1415)) ([eb3101e](https://github.com/damacus/med-tracker/commit/eb3101e14a4aa7197808f05a58b03fb20e9dbc2a))
* **ui:** align actions dropdown trigger with RubyUI docs ([#1414](https://github.com/damacus/med-tracker/issues/1414)) ([f687a26](https://github.com/damacus/med-tracker/commit/f687a26aa8a20f82c4a7b571c3a1c69e6089c32d))
* **ui:** align medication action controls ([#1409](https://github.com/damacus/med-tracker/issues/1409)) ([05c57aa](https://github.com/damacus/med-tracker/commit/05c57aa42dfb50c6b4b636b86e2590fa7981a29a))
* **ui:** align medication actions menu sizing ([#1412](https://github.com/damacus/med-tracker/issues/1412)) ([aaef449](https://github.com/damacus/med-tracker/commit/aaef4490380694a1a036bd28b069f4852d412d65))
* **ui:** align profile and insight controls ([#1416](https://github.com/damacus/med-tracker/issues/1416)) ([e2b3288](https://github.com/damacus/med-tracker/commit/e2b3288f168c9b24f4539160ae1106c3fdb8b97f))
* **ui:** move medication card actions into menu ([#1411](https://github.com/damacus/med-tracker/issues/1411)) ([7e0b8e3](https://github.com/damacus/med-tracker/commit/7e0b8e3e82e0897fdb575ea3825b661ec77b6a0b))
* **ui:** use RubyUI dropdown menu items ([#1413](https://github.com/damacus/med-tracker/issues/1413)) ([d97f066](https://github.com/damacus/med-tracker/commit/d97f0660213b4c6d6fd8c367854a02317452cf64))

## [0.5.3](https://github.com/damacus/med-tracker/compare/v0.5.2...v0.5.3) (2026-06-30)


### Bug Fixes

* **dashboard:** block as-needed cooldown refresh ([#1406](https://github.com/damacus/med-tracker/issues/1406)) ([898cbb4](https://github.com/damacus/med-tracker/commit/898cbb4b3bdafc80d64f97405afad4a059603e54))

## [0.5.2](https://github.com/damacus/med-tracker/compare/v0.5.1...v0.5.2) (2026-06-30)


### Bug Fixes

* **auth:** restore household membership bootstrap ([#1403](https://github.com/damacus/med-tracker/issues/1403)) ([8661aa8](https://github.com/damacus/med-tracker/commit/8661aa8d76d86a7f37f42f9f16515bf10cf9b692))

## [0.5.1](https://github.com/damacus/med-tracker/compare/v0.5.0...v0.5.1) (2026-06-30)


### Bug Fixes

* **db:** allow login-time person lookup under RLS ([#1402](https://github.com/damacus/med-tracker/issues/1402)) ([2133171](https://github.com/damacus/med-tracker/commit/2133171b11a85aceb403713a72b3d6e1f9d75956))
* **db:** harden pre-0.5 database upgrades ([#1401](https://github.com/damacus/med-tracker/issues/1401)) ([5b5d35a](https://github.com/damacus/med-tracker/commit/5b5d35a38703ae432896e229eb9f6d727012c4f7))
* **ui:** align shell and action controls ([#1399](https://github.com/damacus/med-tracker/issues/1399)) ([e7d752e](https://github.com/damacus/med-tracker/commit/e7d752e9e2035f0bc4340d4dd3be88337fa22af3))

## [0.5.0](https://github.com/damacus/med-tracker/compare/v0.4.0...v0.5.0) (2026-06-30)


### ⚠ BREAKING CHANGES

* **tenancy:** Hosted multi-tenant boundaries ([#1394](https://github.com/damacus/med-tracker/issues/1394))

### Features

* implement notification preferences and private-by-default push content ([#1353](https://github.com/damacus/med-tracker/issues/1353)) ([abeb8c9](https://github.com/damacus/med-tracker/commit/abeb8c9e1d3f406f3d406ce845d6b0e6afdb810c))
* **schedules:** Add medication pause support across schedules and reminders ([#1393](https://github.com/damacus/med-tracker/issues/1393)) ([1bf12b2](https://github.com/damacus/med-tracker/commit/1bf12b204267527589a7eb68bf00498070662778))
* **tenancy:** Hosted multi-tenant boundaries ([#1394](https://github.com/damacus/med-tracker/issues/1394)) ([4488d82](https://github.com/damacus/med-tracker/commit/4488d82d542849edb941ecc4e6302a439ff18971))


### Bug Fixes

* **a11y:** improve icon-only button accessibility ([#1391](https://github.com/damacus/med-tracker/issues/1391)) ([20e66d0](https://github.com/damacus/med-tracker/commit/20e66d01fa32296f7ae841b778814458ef6cf5a3))
* authorize direct medication onboarding plans ([#1385](https://github.com/damacus/med-tracker/issues/1385)) ([6890a2c](https://github.com/damacus/med-tracker/commit/6890a2c3a5176f2c262a6941b92e85257ad90560))
* disable active storage direct uploads ([#1381](https://github.com/damacus/med-tracker/issues/1381)) ([63698b4](https://github.com/damacus/med-tracker/commit/63698b4a22e5ebff0baf6742c698ca3380513269))
* preserve invite-only default for household owner deployments ([#1382](https://github.com/damacus/med-tracker/issues/1382)) ([44e18c0](https://github.com/damacus/med-tracker/commit/44e18c09476cc04f9cd7459c20e131650b6fc5e3))
* redact sensitive telemetry attributes ([#1357](https://github.com/damacus/med-tracker/issues/1357)) ([bc3ed1b](https://github.com/damacus/med-tracker/commit/bc3ed1bdae219cacbefcfbe4027267bf05d3fff4))
* remove seeded admin credentials from docs ([#1383](https://github.com/damacus/med-tracker/issues/1383)) ([f26c6dd](https://github.com/damacus/med-tracker/commit/f26c6ddb7b30a728d11b6829856e315625f93528))
* secure mutation and API auth boundaries ([#1389](https://github.com/damacus/med-tracker/issues/1389)) ([19b5a53](https://github.com/damacus/med-tracker/commit/19b5a5326bce2ca6388426ab78b40dfd18cf78d3))
* **tenancy:** harden scoped pickers and mfa freshness ([#1398](https://github.com/damacus/med-tracker/issues/1398)) ([8145c3a](https://github.com/damacus/med-tracker/commit/8145c3a95a8e7733160d46ec479e97957ee00f40))
* **timeline:** scope refresh streams to authorized records ([#1358](https://github.com/damacus/med-tracker/issues/1358)) ([19ee149](https://github.com/damacus/med-tracker/commit/19ee149b6223504f6a79ceac6c00df80cb08e268))


### Performance Improvements

* ⚡ Bolt: Use .size instead of .count for collection rendering in PersonSelection component ([#1392](https://github.com/damacus/med-tracker/issues/1392)) ([231ee70](https://github.com/damacus/med-tracker/commit/231ee7038c29d4f109d4802290c83d307518edad))
* bulk load admin user membership roles ([#1397](https://github.com/damacus/med-tracker/issues/1397)) ([c901d54](https://github.com/damacus/med-tracker/commit/c901d54c59298c93460c17d523e76d6971946bf4))

## [0.4.0](https://github.com/damacus/med-tracker/compare/v0.3.71...v0.4.0) (2026-06-23)


### ⚠ BREAKING CHANGES

* **households:** global routes, legacy User role authorization, old invitations, old API session binding, account subscription plans, and tenantless person/location assumptions are replaced by household-scoped routes, memberships, explicit person grants, and forced PostgreSQL RLS.

### Features

* **households:** replace global auth with household tenancy ([#1380](https://github.com/damacus/med-tracker/issues/1380)) ([7c8b84d](https://github.com/damacus/med-tracker/commit/7c8b84d290fdcb4e86e2119c3df4727798123dc8))


### Bug Fixes

* 🛡️ Sentinel: High Fix DOM-based Stored XSS in Schedule Form ([#1372](https://github.com/damacus/med-tracker/issues/1372)) ([921354a](https://github.com/damacus/med-tracker/commit/921354a7db28cfc6c9b29211179f05aaf4d61a6c))
* 🛡️ Sentinel: Medium Fix XSS vulnerability in global search ([#1371](https://github.com/damacus/med-tracker/issues/1371)) ([c6c6351](https://github.com/damacus/med-tracker/commit/c6c6351a319251a1bd31086e24e19f19a90e27d7))
* block deactivated user authentication ([#1356](https://github.com/damacus/med-tracker/issues/1356)) ([615509b](https://github.com/damacus/med-tracker/commit/615509b49566e5f9809ad4512d64601e106085e7))
* use hasMenuItemTarget for empty check ([#1368](https://github.com/damacus/med-tracker/issues/1368)) ([60ef344](https://github.com/damacus/med-tracker/commit/60ef3442788d475828c81f99154c6dcc8b37e9f8))


### Performance Improvements

* Memoize dashboard blocked reasons ([#1373](https://github.com/damacus/med-tracker/issues/1373)) ([66368b2](https://github.com/damacus/med-tracker/commit/66368b2ef76e9828e5a44405953b0b62b5365be0))

## [0.3.71](https://github.com/damacus/med-tracker/compare/v0.3.70...v0.3.71) (2026-06-09)


### Performance Improvements

* memoize audit log user label ([#1344](https://github.com/damacus/med-tracker/issues/1344)) ([dfed7ca](https://github.com/damacus/med-tracker/commit/dfed7ca65b2ddb7fc8215454a9e2e89955cbc174))

## [0.3.70](https://github.com/damacus/med-tracker/compare/v0.3.69...v0.3.70) (2026-06-09)


### Bug Fixes

* rubocop offenses + document module_function mutation limitation ([e2a665c](https://github.com/damacus/med-tracker/commit/e2a665c0ffa15c97a27cbbbfef038f275e42e900))

## [0.3.69](https://github.com/damacus/med-tracker/compare/v0.3.68...v0.3.69) (2026-06-09)


### Features

* redesign admin operations console ([#1346](https://github.com/damacus/med-tracker/issues/1346)) ([8dfa1cc](https://github.com/damacus/med-tracker/commit/8dfa1cc15f5b522fafc5ae8706a1ff1f8e99d583))


### Bug Fixes

* stabilize dose meter styling ([#1342](https://github.com/damacus/med-tracker/issues/1342)) ([4085dc3](https://github.com/damacus/med-tracker/commit/4085dc36c06f3acee3ecf76182bba9cbcbd0cfab))

## [0.3.68](https://github.com/damacus/med-tracker/compare/v0.3.67...v0.3.68) (2026-06-08)


### Features

* improve auth recovery UI ([#1340](https://github.com/damacus/med-tracker/issues/1340)) ([a088e8b](https://github.com/damacus/med-tracker/commit/a088e8b5b540be4d87383dc05ec2045275fd8f00))

## [0.3.67](https://github.com/damacus/med-tracker/compare/v0.3.66...v0.3.67) (2026-06-08)


### Bug Fixes

* clear orphaned MFA recovery state ([#1338](https://github.com/damacus/med-tracker/issues/1338)) ([5598142](https://github.com/damacus/med-tracker/commit/5598142f90a3bd595a91a66e35191cedafc5bb66))

## [0.3.66](https://github.com/damacus/med-tracker/compare/v0.3.65...v0.3.66) (2026-06-08)


### Features

* Add dose progress and audit context ([#1332](https://github.com/damacus/med-tracker/issues/1332)) ([dd03b7f](https://github.com/damacus/med-tracker/commit/dd03b7fb92476d7337c8cc4a85bc837483d30959))
* Implement passkey registration ([#1334](https://github.com/damacus/med-tracker/issues/1334)) ([58d091c](https://github.com/damacus/med-tracker/commit/58d091ca2a8ff7f8689a9d42e16629c86e5df000))


### Bug Fixes

* Fix passkey removal MFA return flow ([#1336](https://github.com/damacus/med-tracker/issues/1336)) ([22ff115](https://github.com/damacus/med-tracker/commit/22ff1157f2014d45fb857f2d8a917a513eac9580))

## [0.3.65](https://github.com/damacus/med-tracker/compare/v0.3.64...v0.3.65) (2026-06-02)


### Performance Improvements

* memoize person card carer state ([#1321](https://github.com/damacus/med-tracker/issues/1321)) ([a974f15](https://github.com/damacus/med-tracker/commit/a974f1590bc701ba78d8ee4cdafeadbcb480b6bf))

## [0.3.64](https://github.com/damacus/med-tracker/compare/v0.3.63...v0.3.64) (2026-06-01)


### Features

* refresh app icon branding ([#1320](https://github.com/damacus/med-tracker/issues/1320)) ([ded0fe6](https://github.com/damacus/med-tracker/commit/ded0fe653b396d6555d5a7a62caafabbcac6e6eb))


### Bug Fixes

* handle dose default handoff ([#1316](https://github.com/damacus/med-tracker/issues/1316)) ([eb3e36a](https://github.com/damacus/med-tracker/commit/eb3e36a8031b809696acde821dd57d5f497cf314))

## [0.3.63](https://github.com/damacus/med-tracker/compare/v0.3.62...v0.3.63) (2026-05-25)


### Features

* support medication plans ([#1313](https://github.com/damacus/med-tracker/issues/1313)) ([6e413f0](https://github.com/damacus/med-tracker/commit/6e413f0bc5a4ee657896a297826735c29fb1cee1))


### Bug Fixes

* render schedule frequency preview with turbo ([#1312](https://github.com/damacus/med-tracker/issues/1312)) ([d48d707](https://github.com/damacus/med-tracker/commit/d48d70770bbdf439231c92e59254018f68ef634f))
* suppress reminders after medication taken ([#1310](https://github.com/damacus/med-tracker/issues/1310)) ([8c300e1](https://github.com/damacus/med-tracker/commit/8c300e124b3378d4c65b6acef4465cb2fceb1bc0))


### Performance Improvements

* preload reminder schedules ([#1297](https://github.com/damacus/med-tracker/issues/1297)) ([1837870](https://github.com/damacus/med-tracker/commit/1837870f5232076a8d3e92b70b7008e4e38335bc))

## [0.3.62](https://github.com/damacus/med-tracker/compare/v0.3.61...v0.3.62) (2026-05-25)


### Bug Fixes

* limit medication reminders to due doses ([#1303](https://github.com/damacus/med-tracker/issues/1303)) ([d90f6fa](https://github.com/damacus/med-tracker/commit/d90f6fa3a707f7fbe68f0c70bc4d0a938848d5df))

## [0.3.61](https://github.com/damacus/med-tracker/compare/v0.3.60...v0.3.61) (2026-05-21)


### Bug Fixes

* add medication dosages separately ([#1298](https://github.com/damacus/med-tracker/issues/1298)) ([d8d00b8](https://github.com/damacus/med-tracker/commit/d8d00b8d9c55825fee38f8e89395a21df189f863))
* trim production image packages ([#1299](https://github.com/damacus/med-tracker/issues/1299)) ([08c2869](https://github.com/damacus/med-tracker/commit/08c2869b5efef1ec0b0ff5ffadc426ad343eea7d))

## [0.3.60](https://github.com/damacus/med-tracker/compare/v0.3.59...v0.3.60) (2026-05-15)


### Features

* share non-prescribed medications directly ([#1282](https://github.com/damacus/med-tracker/issues/1282)) ([c6921a8](https://github.com/damacus/med-tracker/commit/c6921a826490a8ea2a62a44e05addcc002832054))


### Bug Fixes

* honor TZ for Rails time zone ([#1292](https://github.com/damacus/med-tracker/issues/1292)) ([c94626e](https://github.com/damacus/med-tracker/commit/c94626e72558044f2db868784a5afb049b88582c))

## [0.3.59](https://github.com/damacus/med-tracker/compare/v0.3.58...v0.3.59) (2026-05-14)


### Features

* add Open Products Facts medicine barcode lookup ([#1279](https://github.com/damacus/med-tracker/issues/1279)) ([eb4c172](https://github.com/damacus/med-tracker/commit/eb4c17250a4aac26a96c8dbc2630b4edb89c7f35))
* add Tesco Health Paracetamol 500mg Tablets to curated products ([#1278](https://github.com/damacus/med-tracker/issues/1278)) ([86e439e](https://github.com/damacus/med-tracker/commit/86e439eb607bb4758f59511b6e6de249d9d2233c))


### Bug Fixes

* resolve mobile overflow ([#1273](https://github.com/damacus/med-tracker/issues/1273)) ([26b4dd6](https://github.com/damacus/med-tracker/commit/26b4dd63edced0dd52a1d35447b5e9cd5d19adf8))

## [0.3.58](https://github.com/damacus/med-tracker/compare/v0.3.57...v0.3.58) (2026-05-13)


### Features

* show PIL links in medication finder ([#1270](https://github.com/damacus/med-tracker/issues/1270)) ([348a69d](https://github.com/damacus/med-tracker/commit/348a69d8fb5a6f21dd7cf3603399e32ff6f14f61))


### Bug Fixes

* align medication restock permissions ([0c6867a](https://github.com/damacus/med-tracker/commit/0c6867aeb4a184f08af8b273315b2b257e43b4eb))

## [0.3.57](https://github.com/damacus/med-tracker/compare/v0.3.56...v0.3.57) (2026-05-12)


### Features

* add profile avatars ([#1260](https://github.com/damacus/med-tracker/issues/1260)) ([a65849f](https://github.com/damacus/med-tracker/commit/a65849f40afc6c7dffba4abbbda463819265910d))
* surface existing stock matches ([#1259](https://github.com/damacus/med-tracker/issues/1259)) ([b27092b](https://github.com/damacus/med-tracker/commit/b27092bb5cff241f621ddf4ee45fe8d5de8fdde7))


### Bug Fixes

* route scan restock match json ([#1262](https://github.com/damacus/med-tracker/issues/1262)) ([951755f](https://github.com/damacus/med-tracker/commit/951755f3ae10ad9d0648e878976c9d6662673711))

## [0.3.56](https://github.com/damacus/med-tracker/compare/v0.3.55...v0.3.56) (2026-05-12)


### Features

* add dashboard person selector ([#1252](https://github.com/damacus/med-tracker/issues/1252)) ([dede128](https://github.com/damacus/med-tracker/commit/dede128efba73470a28055aaf235ddd894969a86))
* Add redacted auth token audit logging ([#1256](https://github.com/damacus/med-tracker/issues/1256)) ([fb28e54](https://github.com/damacus/med-tracker/commit/fb28e547cf201f7c729aea1536e4f6a9844f647f))
* improve audit log details ([#1253](https://github.com/damacus/med-tracker/issues/1253)) ([43d2d7f](https://github.com/damacus/med-tracker/commit/43d2d7fbf0cf402b1f1358d0d17e80210dbc1b55))
* simplify mobile dashboard person selector ([#1257](https://github.com/damacus/med-tracker/issues/1257)) ([f80ea1a](https://github.com/damacus/med-tracker/commit/f80ea1a26969f85fbf61d39d30c95dff474ab800))

## [0.3.55](https://github.com/damacus/med-tracker/compare/v0.3.54...v0.3.55) (2026-05-12)


### Features

* add invitation cancellation ([#1247](https://github.com/damacus/med-tracker/issues/1247)) ([2806955](https://github.com/damacus/med-tracker/commit/280695546d3006b3c48290c1ec1879b8fb78b979))


### Bug Fixes

* add invitation translations and policy updates ([#1246](https://github.com/damacus/med-tracker/issues/1246)) ([bc7639b](https://github.com/damacus/med-tracker/commit/bc7639b3c2572b25e45d3e46d290a43c393a466d))
* add missing translations for all locales ([d8d56c0](https://github.com/damacus/med-tracker/commit/d8d56c0bcf0f8c137434a3171997f35175183d04))
* allow daily scheduled doses after reset ([#1250](https://github.com/damacus/med-tracker/issues/1250)) ([5c4ce9f](https://github.com/damacus/med-tracker/commit/5c4ce9fc972ec7db8a1d5c7a14a0567a5346cfb7))

## [0.3.54](https://github.com/damacus/med-tracker/compare/v0.3.53...v0.3.54) (2026-05-12)


### Features

* Add inventory barcode restock flow ([#1240](https://github.com/damacus/med-tracker/issues/1240)) ([0917df1](https://github.com/damacus/med-tracker/commit/0917df1693439a69e4d46d76f6357b4858ef7461))
* edit medication display names ([#1242](https://github.com/damacus/med-tracker/issues/1242)) ([df491a1](https://github.com/damacus/med-tracker/commit/df491a108a471b56cd65e7314c7249a2b96e0e59))


### Bug Fixes

* filter invalid take medication log payload ([a20b242](https://github.com/damacus/med-tracker/commit/a20b2426d503017620037598a1eefd492def3b0e))
* open medication edit at top level ([#1226](https://github.com/damacus/med-tracker/issues/1226)) ([f7c20a0](https://github.com/damacus/med-tracker/commit/f7c20a06618f678972ef89cd23f63048c99f8d24))

## [0.3.53](https://github.com/damacus/med-tracker/compare/v0.3.52...v0.3.53) (2026-05-11)


### Bug Fixes

* improve smart insights CTA ([#1227](https://github.com/damacus/med-tracker/issues/1227)) ([3c4579c](https://github.com/damacus/med-tracker/commit/3c4579ccda86587b14585fe0d4f54c07b44eed6d))

## [0.3.52](https://github.com/damacus/med-tracker/compare/v0.3.51...v0.3.52) (2026-05-11)


### Features

* Add friendly medication display names ([#1220](https://github.com/damacus/med-tracker/issues/1220)) ([c4a4534](https://github.com/damacus/med-tracker/commit/c4a45346b940fdfc37fd021b48bfa02e08b6cb8e))
* add material medication icons ([#1222](https://github.com/damacus/med-tracker/issues/1222)) ([9506503](https://github.com/damacus/med-tracker/commit/9506503cba7e70b96d98a79171b749c42ad1fbba))
* rebuild smart insights ([#1223](https://github.com/damacus/med-tracker/issues/1223)) ([82b73fe](https://github.com/damacus/med-tracker/commit/82b73fe95956986ce00edd76d80ac575c931529e))
* show git metadata on profile ([#1221](https://github.com/damacus/med-tracker/issues/1221)) ([b55d5a6](https://github.com/damacus/med-tracker/commit/b55d5a6f9f06751f66d00e6d2d552e8fbe10b675))
* split dashboard medication timing ([#1200](https://github.com/damacus/med-tracker/issues/1200)) ([cebf450](https://github.com/damacus/med-tracker/commit/cebf450f05e6e6210bfb578a4bc8f7d550945e50))


### Bug Fixes

* **ci:** Allow PR comments from integration ([#1208](https://github.com/damacus/med-tracker/issues/1208)) ([87b0b62](https://github.com/damacus/med-tracker/commit/87b0b62d98237cfbba64b756913ded24f6d269e7))
* constrain inventory view links to top frame ([#1210](https://github.com/damacus/med-tracker/issues/1210)) ([bb956af](https://github.com/damacus/med-tracker/commit/bb956afc4498e52bbf39d1baba5f17bc79b2a737))
* **security:** Fix Unvalidated Data Exposure bypass ([#1204](https://github.com/damacus/med-tracker/issues/1204)) ([457616e](https://github.com/damacus/med-tracker/commit/457616e3b5a193e0edefbe27dd005d757ecb5716))
* tighten dashboard schedule layout ([#1224](https://github.com/damacus/med-tracker/issues/1224)) ([39e40c5](https://github.com/damacus/med-tracker/commit/39e40c569203d6f2efbd628e580188711728e936))

## [0.3.51](https://github.com/damacus/med-tracker/compare/v0.3.50...v0.3.51) (2026-05-10)


### Features

* add gummy dosage unit and grocery vitamin search tooling ([#1197](https://github.com/damacus/med-tracker/issues/1197)) ([7dfcf06](https://github.com/damacus/med-tracker/commit/7dfcf06fbd55def9358446ad02b1635bd405928a))
* **audit:** extend audit trail to medication lifecycle and AI suggestions ([#1192](https://github.com/damacus/med-tracker/issues/1192)) ([93c2a64](https://github.com/damacus/med-tracker/commit/93c2a64342f4fa401b8e5838b70ddd8cad5f89cf))
* time-only dose entry with separate prior-day form ([#1194](https://github.com/damacus/med-tracker/issues/1194)) ([9033095](https://github.com/damacus/med-tracker/commit/9033095e0b98ff5be32bc6378a3b633285e411b9))

## [0.3.50](https://github.com/damacus/med-tracker/compare/v0.3.49...v0.3.50) (2026-05-09)


### Features

* add audit logging for external medicine lookups ([#1191](https://github.com/damacus/med-tracker/issues/1191)) ([84de049](https://github.com/damacus/med-tracker/commit/84de0496dc5ce14f79f076a65d8775a3735b11f2))
* Add inventory adjustment feature for medications ([#1186](https://github.com/damacus/med-tracker/issues/1186)) ([790116b](https://github.com/damacus/med-tracker/commit/790116b65d13af96a064802d118501a5557adc85))
* anchor global search under sidebar ([#1182](https://github.com/damacus/med-tracker/issues/1182)) ([a3b0586](https://github.com/damacus/med-tracker/commit/a3b0586dccc596d364d3c1b6bf1fa6cb1b2371e9))
* Map branded AMPP barcodes to generic VMP medications ([#1188](https://github.com/damacus/med-tracker/issues/1188)) ([a5b7e50](https://github.com/damacus/med-tracker/commit/a5b7e50c65b513e801ca28f4947d41e9fb3a37b9))
* pluralise countable dose units (tablet, capsule, etc.) ([#1184](https://github.com/damacus/med-tracker/issues/1184)) ([baac88e](https://github.com/damacus/med-tracker/commit/baac88ecfd5270dd88e6421c058b8533e2d1364e))


### Bug Fixes

* harden medication wizard against premature & duplicate submits ([#1190](https://github.com/damacus/med-tracker/issues/1190)) ([385916f](https://github.com/damacus/med-tracker/commit/385916f55a5d12681624c05fd9896ce6856e003a))
* improve dark mode icon contrast ([#1181](https://github.com/damacus/med-tracker/issues/1181)) ([c16bc79](https://github.com/damacus/med-tracker/commit/c16bc795073cb31eb1d774314604bbfdc0207401))
* validate effective OIDC redirect URI and strip APP_URL trailing slash ([#1185](https://github.com/damacus/med-tracker/issues/1185)) ([f372970](https://github.com/damacus/med-tracker/commit/f372970d4dc818b27b1fcc94df72649f1b9e04bc))

## [0.3.49](https://github.com/damacus/med-tracker/compare/v0.3.48...v0.3.49) (2026-05-06)


### Features

* add global search command palette ([#1177](https://github.com/damacus/med-tracker/issues/1177)) ([15ab7d0](https://github.com/damacus/med-tracker/commit/15ab7d061b218bf592e8a652fd918fa86a7525ec))


### Bug Fixes

* support decimal dose inventory ([#1176](https://github.com/damacus/med-tracker/issues/1176)) ([1240041](https://github.com/damacus/med-tracker/commit/1240041d9b489e14a0a8ac34528495b4e2f73a32))

## [0.3.48](https://github.com/damacus/med-tracker/compare/v0.3.47...v0.3.48) (2026-05-06)


### Features

* add medication assignment flow ([#1174](https://github.com/damacus/med-tracker/issues/1174)) ([15a5514](https://github.com/damacus/med-tracker/commit/15a55148ee935e02c45e6d9965fb1af990d81d62))
* add turbo streams for CRUD flows ([#1171](https://github.com/damacus/med-tracker/issues/1171)) ([09be6e9](https://github.com/damacus/med-tracker/commit/09be6e9547e94c34dd802b901261ed001e991127)), closes [#694](https://github.com/damacus/med-tracker/issues/694)
* add username-less passkey login ([#1170](https://github.com/damacus/med-tracker/issues/1170)) ([ad40cbf](https://github.com/damacus/med-tracker/commit/ad40cbfed3557e27f449225e34699d59587eaf67))


### Bug Fixes

* standardize UI iconography ([#1175](https://github.com/damacus/med-tracker/issues/1175)) ([d6b4458](https://github.com/damacus/med-tracker/commit/d6b4458648e67f23b981ee3a13c931a85116e9b3))


### Performance Improvements

* ⚡ Bolt: Resolve N+1 Query in Form View ([#1165](https://github.com/damacus/med-tracker/issues/1165)) ([ed53634](https://github.com/damacus/med-tracker/commit/ed53634055e0fe134be569239a23b99d47c8479b))
* bulk load family dashboard dose sources ([#1169](https://github.com/damacus/med-tracker/issues/1169)) ([4ef4cef](https://github.com/damacus/med-tracker/commit/4ef4cef3ead45af852f8798dafa1d7e6e9c84b03))

## [0.3.47](https://github.com/damacus/med-tracker/compare/v0.3.46...v0.3.47) (2026-04-30)


### Bug Fixes

* trigger release ([26454f2](https://github.com/damacus/med-tracker/commit/26454f21a5377a69dab553337373e1bcf4ed522e))

## [0.3.46](https://github.com/damacus/med-tracker/compare/v0.3.45...v0.3.46) (2026-04-30)


### Features

* Add offline-first medication sync ([#1150](https://github.com/damacus/med-tracker/issues/1150)) ([cbebb74](https://github.com/damacus/med-tracker/commit/cbebb7433486e7a1725bb949f9f3f82fc9199b8a))

## [0.3.45](https://github.com/damacus/med-tracker/compare/v0.3.44...v0.3.45) (2026-04-30)


### Bug Fixes

* show zitadel sso in invite-only login ([b7a6bf0](https://github.com/damacus/med-tracker/commit/b7a6bf0d36f579353543f7cdcb2a699dd6fb3333))

## [0.3.44](https://github.com/damacus/med-tracker/compare/v0.3.43...v0.3.44) (2026-04-29)


### Features

* Add paid AI medication help guardrails ([#1148](https://github.com/damacus/med-tracker/issues/1148)) ([3b6babd](https://github.com/damacus/med-tracker/commit/3b6babdc0277bbcbee31addefd9baec5b9fc666e))

## [0.3.43](https://github.com/damacus/med-tracker/compare/v0.3.42...v0.3.43) (2026-04-29)


### Features

* elevate OIDC button and restore version identifier on login page ([#1145](https://github.com/damacus/med-tracker/issues/1145)) ([f3a36b6](https://github.com/damacus/med-tracker/commit/f3a36b621638b9cbd39c99ce0d52c9897a48386d))

## [0.3.42](https://github.com/damacus/med-tracker/compare/v0.3.41...v0.3.42) (2026-04-29)


### Features

* redesign login page ([#1134](https://github.com/damacus/med-tracker/issues/1134)) ([936b26d](https://github.com/damacus/med-tracker/commit/936b26da3412484a1517bd7fbae9680699893817))

## [0.3.41](https://github.com/damacus/med-tracker/compare/v0.3.40...v0.3.41) (2026-04-28)


### Features

* record historical dose times ([#1133](https://github.com/damacus/med-tracker/issues/1133)) ([2801034](https://github.com/damacus/med-tracker/commit/2801034d823ca68522a49cf1ff6e756b59098c74))


### Bug Fixes

* stabilize OIDC local setup ([#1130](https://github.com/damacus/med-tracker/issues/1130)) ([2458b18](https://github.com/damacus/med-tracker/commit/2458b185554b6f3b1371d578c983b0007b35f698))
* update metric icons ([#1135](https://github.com/damacus/med-tracker/issues/1135)) ([494e978](https://github.com/damacus/med-tracker/commit/494e9780fbd704ae647a31c13ab543b3376df965))

## [0.3.40](https://github.com/damacus/med-tracker/compare/v0.3.39...v0.3.40) (2026-04-27)


### Bug Fixes

* make dev rebuild work with postgres 18 ([#1127](https://github.com/damacus/med-tracker/issues/1127)) ([0e4c7d3](https://github.com/damacus/med-tracker/commit/0e4c7d39ef457d327a8fb4fbe45c89cfe6108211))

## [0.3.39](https://github.com/damacus/med-tracker/compare/v0.3.38...v0.3.39) (2026-04-27)


### Bug Fixes

* tighten carer policy access ([#1117](https://github.com/damacus/med-tracker/issues/1117)) ([452a2b7](https://github.com/damacus/med-tracker/commit/452a2b77162404148641879eef771ff6666f9e24))
* wrap long medication names ([#1125](https://github.com/damacus/med-tracker/issues/1125)) ([c91e653](https://github.com/damacus/med-tracker/commit/c91e653569d3d6004b8e8e01333c5174716c86f5))

## [0.3.38](https://github.com/damacus/med-tracker/compare/v0.3.37...v0.3.38) (2026-04-26)


### Features

* enrich medication import and onboarding ([#1115](https://github.com/damacus/med-tracker/issues/1115)) ([4addce5](https://github.com/damacus/med-tracker/commit/4addce5153fb9c2d0e48648cc473134d9a1ede65))


### Bug Fixes

* harden cookies and add auth coverage ([#1109](https://github.com/damacus/med-tracker/issues/1109)) ([523569d](https://github.com/damacus/med-tracker/commit/523569d0b585bb0a9825b8aa0490a38140a2295c))
* **security:** prevent open redirect via return_to parameter ([#1104](https://github.com/damacus/med-tracker/issues/1104)) ([368151b](https://github.com/damacus/med-tracker/commit/368151ba78c01f8d788ee853fd831fb9c6dd70a3))
* **security:** sanitize return_to href sinks and scope native device token create ([#1108](https://github.com/damacus/med-tracker/issues/1108)) ([1dd12b4](https://github.com/damacus/med-tracker/commit/1dd12b440fa0ab5cf7fc6d4d85bb59e59b576297))
* **security:** sanitize return_to href sinks and scope native device token create ([#1111](https://github.com/damacus/med-tracker/issues/1111)) ([5349267](https://github.com/damacus/med-tracker/commit/5349267e311abac8fdd0a0b2330a583bc9e879fd))

## [0.3.37](https://github.com/damacus/med-tracker/compare/v0.3.36...v0.3.37) (2026-04-20)


### Features

* add initial architecture decision records (ADRs 1-5) ([0f08434](https://github.com/damacus/med-tracker/commit/0f08434403527ca5a84f81e08f44bdb26aa8ec5f))
* add local NHS dm+d barcode import and lookup ([#1098](https://github.com/damacus/med-tracker/issues/1098)) ([527d79b](https://github.com/damacus/med-tracker/commit/527d79bb185a5ba8c01f5ab75025d46b84291742))
* add OIDC enhancements ([c80be98](https://github.com/damacus/med-tracker/commit/c80be98fc180ed74c96dd385a31194bc0a880764))
* **nhs-dmd:** import release GTIN data and persist dm+d identity ([59b11dd](https://github.com/damacus/med-tracker/commit/59b11ddbc9e9f33ec9a04753e4b8b964f9905b9b))
* publish medication domain events ([#1093](https://github.com/damacus/med-tracker/issues/1093)) ([6ad450c](https://github.com/damacus/med-tracker/commit/6ad450c05adc5bbc5061b1fb9245da641f96bd11))
* unify M3 surfaces and fix medication workflow regressions ([6f172b1](https://github.com/damacus/med-tracker/commit/6f172b19f4d699a29514caf16594ac633203be13))


### Bug Fixes

* **dashboard:** remove duplicate right-rail sections ([5865c11](https://github.com/damacus/med-tracker/commit/5865c1113c3d9fe8d9a64f436dea6b2193183631))
* ignore blank medication dose rows ([258e8f6](https://github.com/damacus/med-tracker/commit/258e8f661f659714f7b3ca015fd5db1a029fc3cc))
* improve sidebar active contrast ([8ffd101](https://github.com/damacus/med-tracker/commit/8ffd1016e76784fae0058998fcf7fc7b47d79020))
* preserve dose snapshots when editing schedules ([ae1056c](https://github.com/damacus/med-tracker/commit/ae1056ca1ef20bfef9a8d5dc0836edbf4d7b49f1))
* refine medication dose editor ([65fabcd](https://github.com/damacus/med-tracker/commit/65fabcdd7768fe11fc5033025a56fe38db1d42f4))
* unify M3 surfaces and fix medication workflow regressions ([#1095](https://github.com/damacus/med-tracker/issues/1095)) ([6f172b1](https://github.com/damacus/med-tracker/commit/6f172b19f4d699a29514caf16594ac633203be13))

## [0.3.36](https://github.com/damacus/med-tracker/compare/v0.3.35...v0.3.36) (2026-04-13)


### Features

* adopt Material You (M3) design system with expanded i18n coverage ([#1065](https://github.com/damacus/med-tracker/issues/1065)) ([c96186c](https://github.com/damacus/med-tracker/commit/c96186ce79baff6cbad0f86487793c43a572569a))


### Bug Fixes

* 🛡️ Sentinel: [MEDIUM] Fix Unvalidated Data Exposure via to_unsafe_h ([#1079](https://github.com/damacus/med-tracker/issues/1079)) ([35e5b6c](https://github.com/damacus/med-tracker/commit/35e5b6cd2c26ddd651d1ea441f8974b7d6bb3819))
* align admin locale branches ([#1074](https://github.com/damacus/med-tracker/issues/1074)) ([a041fab](https://github.com/damacus/med-tracker/commit/a041fabddb233588713356fd02dd56b41e0c96ef))


### Performance Improvements

* ⚡ Bolt: [optimize location members view] ([#1063](https://github.com/damacus/med-tracker/issues/1063)) ([b3a903d](https://github.com/damacus/med-tracker/commit/b3a903d47f621012e9d9cfb7203779a26834a26a))
* ⚡ Bolt: Replace `.exists?` with `.any?` to leverage preloaded associations ([#1080](https://github.com/damacus/med-tracker/issues/1080)) ([ebdfa75](https://github.com/damacus/med-tracker/commit/ebdfa75f7cd5e02a8034dd3b54aab5f432136320))

## [0.3.35](https://github.com/damacus/med-tracker/compare/v0.3.34...v0.3.35) (2026-03-31)


### Features

* **api:** add mobile api v1 foundation ([6577d5f](https://github.com/damacus/med-tracker/commit/6577d5f0834f885801b1247597182f90fde4a959))


### Bug Fixes

* Extract TakeMedicationService to eliminate duplicated dose-taking logic ([#1052](https://github.com/damacus/med-tracker/issues/1052)) ([71dad99](https://github.com/damacus/med-tracker/commit/71dad99a313499bc311b318ae7fa3b62c39f3e1b))

## [0.3.34](https://github.com/damacus/med-tracker/compare/v0.3.33...v0.3.34) (2026-03-23)


### Features

* 🎨 Palette: [Add placeholders to complex form inputs] ([#1008](https://github.com/damacus/med-tracker/issues/1008)) ([6aadeb0](https://github.com/damacus/med-tracker/commit/6aadeb0b104c44310655de5d6973429fe3e4d036))
* Add Turbo Native Phase 1: detection, native layout, and device token infrastructure ([#1010](https://github.com/damacus/med-tracker/issues/1010)) ([97ba4ad](https://github.com/damacus/med-tracker/commit/97ba4add5f4cc5f24a5a66fa86ed1bd235f16d92))


### Performance Improvements

* ⚡ Bolt: Prevent redundant COUNT query in locations view ([#1013](https://github.com/damacus/med-tracker/issues/1013)) ([6a80eac](https://github.com/damacus/med-tracker/commit/6a80eacef159150ced9031c43f5188b66ef0c9f1))

## [0.3.33](https://github.com/damacus/med-tracker/compare/v0.3.32...v0.3.33) (2026-03-21)


### Features

* 🎨 Palette: Add minimum value to refill quantity input ([#1000](https://github.com/damacus/med-tracker/issues/1000)) ([9ab634f](https://github.com/damacus/med-tracker/commit/9ab634f6ac8616118e75028b5115ec5d81391d51))
* 🛡️ Sentinel: [MEDIUM] Replace Arel.sql with Hash-based ordering ([#1007](https://github.com/damacus/med-tracker/issues/1007)) ([958e224](https://github.com/damacus/med-tracker/commit/958e22453ea9158f92294de23d23d6629e3592f4))


### Bug Fixes

* 🛡️ Sentinel: [High] Fix Insecure Direct Object Reference (IDOR) in LocationMembershipsController ([#1002](https://github.com/damacus/med-tracker/issues/1002)) ([388a358](https://github.com/damacus/med-tracker/commit/388a35886804550fd93acc476737abcd0cfc34f7))
* 🛡️ Sentinel: [HIGH] Fix symbol exhaustion vulnerability in sorting ([#993](https://github.com/damacus/med-tracker/issues/993)) ([b29aacd](https://github.com/damacus/med-tracker/commit/b29aacd567226f3eb97593fe520811b1f185e0d0))


### Performance Improvements

* ⚡ Bolt: optimize reports controller daily compliance n+1 query ([#1003](https://github.com/damacus/med-tracker/issues/1003)) ([9d29792](https://github.com/damacus/med-tracker/commit/9d297920f810ca32755a0afe8a5e34d6899d7e66))

## [0.3.32](https://github.com/damacus/med-tracker/compare/v0.3.31...v0.3.32) (2026-03-14)


### Bug Fixes

* 🛡️ Sentinel: [High] Fix IDOR vulnerabilities in admin controllers ([#978](https://github.com/damacus/med-tracker/issues/978)) ([e3a45d2](https://github.com/damacus/med-tracker/commit/e3a45d2484cbd3e4a2e8a8c3643e6b71441d439e))


### Performance Improvements

* ⚡ Bolt: Use Enumerable#find to avoid N+1 queries when looking up default dosages ([#982](https://github.com/damacus/med-tracker/issues/982)) ([c8fb98c](https://github.com/damacus/med-tracker/commit/c8fb98c12acc50565cb9a205d68ab584ef98be94))

## [0.3.31](https://github.com/damacus/med-tracker/compare/v0.3.30...v0.3.31) (2026-03-12)


### Features

* 🎨 Palette: [Add descriptive placeholders to location forms] ([#972](https://github.com/damacus/med-tracker/issues/972)) ([52d45a1](https://github.com/damacus/med-tracker/commit/52d45a1fe4e0cdbcf9cb2684454e6f7dcb136d61))
* Add frequency suggestion badges and fix wizard dosage list update ([#964](https://github.com/damacus/med-tracker/issues/964)) ([652e8a0](https://github.com/damacus/med-tracker/commit/652e8a06da1a429ad49884bc0ab5d71b4d37a99b))
* allow admins to resend invitations ([#975](https://github.com/damacus/med-tracker/issues/975)) ([8e0d262](https://github.com/damacus/med-tracker/commit/8e0d2624ae0240643ca82465f5872f2d56af03a4))
* block child signup paths ([#973](https://github.com/damacus/med-tracker/issues/973)) ([0aab6da](https://github.com/damacus/med-tracker/commit/0aab6da4f774737566fbf0ed083d72768d1fe2b6))
* implement barcode scanner UI component ([#966](https://github.com/damacus/med-tracker/issues/966)) ([87a4ba5](https://github.com/damacus/med-tracker/commit/87a4ba5edc689c76ee95c77c692d01cf515b1844))
* implement barcode scanner UI component with camera integration ([87a4ba5](https://github.com/damacus/med-tracker/commit/87a4ba5edc689c76ee95c77c692d01cf515b1844))
* wizard rebuild with experiments preference system ([#977](https://github.com/damacus/med-tracker/issues/977)) ([6b2f382](https://github.com/damacus/med-tracker/commit/6b2f3822d8e192577227822be0b603133d13c536))


### Bug Fixes

* announce form errors to screen readers ([#974](https://github.com/damacus/med-tracker/issues/974)) ([060c6ea](https://github.com/damacus/med-tracker/commit/060c6eadc51132e364ea4537fb60201f9b5c3ecf))
* complete soft-delete account flow ([#965](https://github.com/damacus/med-tracker/issues/965)) ([8334fc0](https://github.com/damacus/med-tracker/commit/8334fc0910f6cb28e182d49cea9cd4a5c655f5af))

## [0.3.30](https://github.com/damacus/med-tracker/compare/v0.3.29...v0.3.30) (2026-03-10)


### Features

* add auto-filtering and partial reloads to admin users ([0aeef40](https://github.com/damacus/med-tracker/commit/0aeef40bed73b6d4e9c9ec8ffb93c6459f4bb867))
* add version badge to all layouts ([f8e079a](https://github.com/damacus/med-tracker/commit/f8e079a5d66e52e8745bc1040488be61aecb39d0))


### Bug Fixes

* add container spacing to audit logs view ([edeeecc](https://github.com/damacus/med-tracker/commit/edeeeccf567e75a452a747c6dc0ee7c3eaa5d69f))
* align admin users table columns ([fdc521d](https://github.com/damacus/med-tracker/commit/fdc521d83f97e547c067df01d8f4d50033546afb))
* center align admin users actions column ([3df746d](https://github.com/damacus/med-tracker/commit/3df746ddeb663f7e8ef76338cd5c0185b2e9d559))
* correctly align admin users table with separate verification column ([ca5b9c7](https://github.com/damacus/med-tracker/commit/ca5b9c73b435ac090513ac899d9a2e330e1d22fe))
* improve push notification UI and robustness ([d9b628f](https://github.com/damacus/med-tracker/commit/d9b628faaa522650bf2a814787bfd221384fcb16))
* include TurboFrameTag helper in admin users index view ([b29a4b4](https://github.com/damacus/med-tracker/commit/b29a4b42593746e0a6b642c644d8863a253de2d9))
* resolve CSP inline style violations and add WebAuthn error handling ([#953](https://github.com/damacus/med-tracker/issues/953)) ([e35147f](https://github.com/damacus/med-tracker/commit/e35147fbff5dcf0e4d097d91e209dc58973a128a))
* resolve NameError, test failures, and improve table padding ([8b7de38](https://github.com/damacus/med-tracker/commit/8b7de38d5d8afe2d3dcf641f9d5baeb874c76dfe))
* resolve NoMethodError, improve table padding, and fix navigation issues ([a5fe591](https://github.com/damacus/med-tracker/commit/a5fe591289b93c294612a1f72cb45413e9f63698))
* resolve text overflow in admin dashboard and tables ([2b8f194](https://github.com/damacus/med-tracker/commit/2b8f1948fd09d2c0cb35317eb4bc6798332afeb4))


### Performance Improvements

* **schedules:** Prevent N+1 query in schedules index view ([#955](https://github.com/damacus/med-tracker/issues/955)) ([1479d0b](https://github.com/damacus/med-tracker/commit/1479d0bacfa8f054884b1df64a7e6d454b89af93))

## [0.3.29](https://github.com/damacus/med-tracker/compare/v0.3.28...v0.3.29) (2026-03-09)


### Features

* simplify login page design  ([#951](https://github.com/damacus/med-tracker/issues/951)) ([00a2b5a](https://github.com/damacus/med-tracker/commit/00a2b5aebc4f85793c4c7e6cbccaf9528cec19c4))


### Performance Improvements

* reduce duplicated browser coverage in slow specs ([#949](https://github.com/damacus/med-tracker/issues/949)) ([70a98b4](https://github.com/damacus/med-tracker/commit/70a98b44efc6234717e200793a75f91b55775b92))

## [0.3.28](https://github.com/damacus/med-tracker/compare/v0.3.27...v0.3.28) (2026-03-09)


### Features

* **people:** show dependent creation location ([#947](https://github.com/damacus/med-tracker/issues/947)) ([4a40fd6](https://github.com/damacus/med-tracker/commit/4a40fd64ce4e3be6007a65f462083c70361fca41))


### Bug Fixes

* passkey registration and several production bug fixes ([#948](https://github.com/damacus/med-tracker/issues/948)) ([4fe5b00](https://github.com/damacus/med-tracker/commit/4fe5b00a60f6259e3a0e18fc6fad0fec55814d9c))
* **ui:** require explicit as-needed dose selection ([#944](https://github.com/damacus/med-tracker/issues/944)) ([571c967](https://github.com/damacus/med-tracker/commit/571c96707734e6e5162266be8eeefd3ed5a140ed))

## [0.3.27](https://github.com/damacus/med-tracker/compare/v0.3.26...v0.3.27) (2026-03-08)


### Bug Fixes

* resolve 422 error on TOTP authentication behind reverse proxy ([#942](https://github.com/damacus/med-tracker/issues/942)) ([120ccbc](https://github.com/damacus/med-tracker/commit/120ccbc93fc1eee79a2c5b7ce6acb78d3f052b58))

## [0.3.26](https://github.com/damacus/med-tracker/compare/v0.3.25...v0.3.26) (2026-03-08)


### Features

* 🎨 Palette: Add ARIA labels to person medication card icon buttons ([#939](https://github.com/damacus/med-tracker/issues/939)) ([68ff449](https://github.com/damacus/med-tracker/commit/68ff4490dd72dd87fcbc27f6d6f8e54e791216d8))


### Bug Fixes

* 🛡️ Sentinel: [HIGH] Fix IDOR in controllers ([#940](https://github.com/damacus/med-tracker/issues/940)) ([3cba131](https://github.com/damacus/med-tracker/commit/3cba13155b1fce0572a737e6c1d1e003c8fe35a3))


### Performance Improvements

* ⚡ Bolt: Prevent N+1 query in Medication consumption estimate ([#938](https://github.com/damacus/med-tracker/issues/938)) ([bd9238b](https://github.com/damacus/med-tracker/commit/bd9238b10107054295672e5e8a1e17417ed29b79))

## [0.3.25](https://github.com/damacus/med-tracker/compare/v0.3.24...v0.3.25) (2026-03-07)


### Features

* **ui:** redesign profile appearance settings ([#932](https://github.com/damacus/med-tracker/issues/932)) ([bfcc6ba](https://github.com/damacus/med-tracker/commit/bfcc6ba171b46fff470a7e53f78413b24c515cdc))


### Performance Improvements

* ⚡ Memoize estimated_daily_consumption to prevent N+1 aggregations ([#930](https://github.com/damacus/med-tracker/issues/930)) ([8b98914](https://github.com/damacus/med-tracker/commit/8b9891415ed17799adf8298955bef79c0843d174))

## [0.3.24](https://github.com/damacus/med-tracker/compare/v0.3.23...v0.3.24) (2026-03-06)


### Features

* **schedules:** require explicit dose selection ([#927](https://github.com/damacus/med-tracker/issues/927)) ([1e9c1b3](https://github.com/damacus/med-tracker/commit/1e9c1b3c24bc29a7b991d7a9087b7e47104ff1c7))
* **ui:** add compact dashboard metric card ([#925](https://github.com/damacus/med-tracker/issues/925)) ([0b7afca](https://github.com/damacus/med-tracker/commit/0b7afca21edf277180dc874ee470f344d7c4d68a))


### Performance Improvements

* ⚡ Bolt: Eliminate repeated queries on active_schedules in Dashboard ([#913](https://github.com/damacus/med-tracker/issues/913)) ([189d5af](https://github.com/damacus/med-tracker/commit/189d5afe5e6029e835398c26c5b1e62eef87890a))

## [0.3.23](https://github.com/damacus/med-tracker/compare/v0.3.22...v0.3.23) (2026-03-06)


### Features

* 🎨 Palette: Add aria-label to refill modal icon button ([b167d5e](https://github.com/damacus/med-tracker/commit/b167d5eb112b484baa027540e174ec1870607796))
* 🎨 Palette: Add placeholders to medication form inputs ([4774d69](https://github.com/damacus/med-tracker/commit/4774d69f802f53543419dc1a121cc6f9d1040998))
* 🎨 Palette: Add placeholders to medication form inputs ([afa1e07](https://github.com/damacus/med-tracker/commit/afa1e07e4070499b457cf171d03824f715fb9586))
* **person-medications:** support explicit dose fields ([f8b717b](https://github.com/damacus/med-tracker/commit/f8b717b0629aca41aa4c323b7ca921b13e12f94f))


### Bug Fixes

* **pwa:** prevent notification subscription logout ([44ca733](https://github.com/damacus/med-tracker/commit/44ca7338f65e42cc466f4344daea631d7fcdf790))

## [0.3.22](https://github.com/damacus/med-tracker/compare/v0.3.21...v0.3.22) (2026-03-05)


### Performance Improvements

* ⚡ [performance] Fix N+1 query in locations members ([#908](https://github.com/damacus/med-tracker/issues/908)) ([1039719](https://github.com/damacus/med-tracker/commit/10397199a6c8c8401880542270ca5a7e392d5e25))
* reuse schedule card data during render ([#912](https://github.com/damacus/med-tracker/issues/912)) ([ac99906](https://github.com/damacus/med-tracker/commit/ac99906e543fc4c6b5f3df519eace7be60c97a60))

## [0.3.21](https://github.com/damacus/med-tracker/compare/v0.3.20...v0.3.21) (2026-03-05)


### Bug Fixes

* **docker:** copy precompiled assets into app public dir ([#906](https://github.com/damacus/med-tracker/issues/906)) ([586903c](https://github.com/damacus/med-tracker/commit/586903c9c550f9abe6d563ed14c2ff3c95cffbc3))
* sync dosages data loss and improve inventory reorder layout ([#905](https://github.com/damacus/med-tracker/issues/905)) ([cd769e1](https://github.com/damacus/med-tracker/commit/cd769e1abb06dc889f0ea4ca32a3e80a19cc6b51))

## [0.3.20](https://github.com/damacus/med-tracker/compare/v0.3.19...v0.3.20) (2026-03-05)


### Bug Fixes

* 🔒 [IDOR] Use policy_scope for model finds in controllers ([#896](https://github.com/damacus/med-tracker/issues/896)) ([f4b983e](https://github.com/damacus/med-tracker/commit/f4b983e8d7cde939276ce20198ab0c5a53739a07))
* medical unit pluralization ([#897](https://github.com/damacus/med-tracker/issues/897)) ([b0ef396](https://github.com/damacus/med-tracker/commit/b0ef39643ab6a91e4298ee66d2fad3cca7354fc7))
* medical unit pluralization in components using Rails pluralize ([e48d1e1](https://github.com/damacus/med-tracker/commit/e48d1e100dbff72cacc68a99c31f1393d0ba6563))
* **perf:** resolve N+1 queries in dashboard schedule query ([#898](https://github.com/damacus/med-tracker/issues/898)) ([b8fcf40](https://github.com/damacus/med-tracker/commit/b8fcf402473ae6232adf850917482d4bd9633e9e))


### Performance Improvements

* ⚡ fix N+1 query in locations medications ([#891](https://github.com/damacus/med-tracker/issues/891)) ([6528dd1](https://github.com/damacus/med-tracker/commit/6528dd14c5885e67f43e62a877b7a82e9e7e416c))
* ⚡ Optimize N+1 queries in People index view ([#895](https://github.com/damacus/med-tracker/issues/895)) ([d8081c1](https://github.com/damacus/med-tracker/commit/d8081c12cefa629760b4f923e51f578149318203))
* ⚡ Optimize rendering dosages to avoid N+1 query ([#890](https://github.com/damacus/med-tracker/issues/890)) ([822fc4b](https://github.com/damacus/med-tracker/commit/822fc4b2463c37a45a35f543f6340b63afe28650))

## [0.3.19](https://github.com/damacus/med-tracker/compare/v0.3.18...v0.3.19) (2026-03-04)


### Features

* optimize initial load performance and improve UI contrast ([58f1546](https://github.com/damacus/med-tracker/commit/58f1546bcb284db869ee6fbc8715bbcc65fa5d7c))

## [0.3.18](https://github.com/damacus/med-tracker/compare/v0.3.17...v0.3.18) (2026-03-04)


### Performance Improvements

* use Enumerable methods to prevent N+1 queries on preloaded associations ([#879](https://github.com/damacus/med-tracker/issues/879)) ([9e37c4f](https://github.com/damacus/med-tracker/commit/9e37c4f8956ac4ba576369100515bb036f8afa23))

## [0.3.17](https://github.com/damacus/med-tracker/compare/v0.3.16...v0.3.17) (2026-03-04)


### Features

* unified medication/schedule addition workflow with global entry point ([#876](https://github.com/damacus/med-tracker/issues/876)) ([5cd3d2c](https://github.com/damacus/med-tracker/commit/5cd3d2ca893c2f9ac503ccc046c7bc8001f1874f))

## [0.3.16](https://github.com/damacus/med-tracker/compare/v0.3.15...v0.3.16) (2026-03-03)


### Features

* convert medication selects to RubyUI Combobox components ([#874](https://github.com/damacus/med-tracker/issues/874)) ([dc3798c](https://github.com/damacus/med-tracker/commit/dc3798cc99f9e3abfc1a87627639ab036307ac96))

## [0.3.15](https://github.com/damacus/med-tracker/compare/v0.3.14...v0.3.15) (2026-03-03)


### Bug Fixes

* **bug sweep:** medication flow, people defaults, and schedule onboarding ([#873](https://github.com/damacus/med-tracker/issues/873)) ([a98389f](https://github.com/damacus/med-tracker/commit/a98389f0a69f56f4d647c344b86cac634b05ba3b))
* **palette:** Add ARIA labels to icon-only buttons in person medication card ([#861](https://github.com/damacus/med-tracker/issues/861)) ([cf7622c](https://github.com/damacus/med-tracker/commit/cf7622ce2886bc7626c1ae5b845585caadc71e81))
* **perf:** memoize estimated_daily_consumption for Medication ([#860](https://github.com/damacus/med-tracker/issues/860)) ([466c5d1](https://github.com/damacus/med-tracker/commit/466c5d195a2bcd27888d800c8204d70818cd7a92))

## [0.3.14](https://github.com/damacus/med-tracker/compare/v0.3.13...v0.3.14) (2026-03-02)


### Features

* add mailer previews and expand RSpec coverage for all email types ([a468f24](https://github.com/damacus/med-tracker/commit/a468f241a2e3cc53a5e883f413e28589f72c042c))
* add unified Add Medication flow with dosage defaults and auto-fill ([33afd80](https://github.com/damacus/med-tracker/commit/33afd808e6d01cfd6a310f3e9189c9bc18409bc3))
* add unlock_account email with HTML template ([250c5dc](https://github.com/damacus/med-tracker/commit/250c5dc7959559e415bbf4b2988337c56d7a32aa))
* add verify_login_change email with HTML template ([84aafb4](https://github.com/damacus/med-tracker/commit/84aafb49856abe494cafa8292f24587b14b4d832))
* convert email templates to use I18n keys and add invitation locale ([d2210a4](https://github.com/damacus/med-tracker/commit/d2210a410807fd8fb2fdad7c66aaf7303a256b63))
* **email:** upgrade shared mailer layouts with branded HTML and text ([68e8c10](https://github.com/damacus/med-tracker/commit/68e8c10edee909031761254291ee166e2b75c945))
* migrate modals to RubyUI Dialog, improve schedule form layout, expand medication categories ([e70fd19](https://github.com/damacus/med-tracker/commit/e70fd19104c945836abbd3b70c91e412a42c4bc6))
* unify schedules and medications into single view, auto-fill defaults ([ce36298](https://github.com/damacus/med-tracker/commit/ce362982f74fcd9597294649d883d69e37eb0fec))
* upgrade InvitationMailer to multipart HTML+text templates ([1e0b3b0](https://github.com/damacus/med-tracker/commit/1e0b3b0ef8689823f3283f2b1a762af8103f9ab5))


### Bug Fixes

* address Copilot PR review comments ([6bd87f3](https://github.com/damacus/med-tracker/commit/6bd87f309db9c4b359632fa24e9f94766782a52d))
* **mailer:** add class attributes, font fallbacks, Outlook border, and separator style ([a289bff](https://github.com/damacus/med-tracker/commit/a289bff22fed3659eaffba1bca7e9a975866f0f9))
* merge duplicate rodauth YAML keys to restore subject translations ([4086d71](https://github.com/damacus/med-tracker/commit/4086d715ad023800ce96e9b66dea14ed6de7f7bb))
* replace text-on-primary with text-primary-foreground for button contrast ([5c0497b](https://github.com/damacus/med-tracker/commit/5c0497bf21e04bceda37de6779cc92b33c11bd6e))
* resolve remaining test failures after unified medication flow ([08456e1](https://github.com/damacus/med-tracker/commit/08456e150d93b0c38177fd79e8ae85183cfc47cd))
* restore locations key and fix duplicate layouts key in locale files ([6346c97](https://github.com/damacus/med-tracker/commit/6346c97d88d247689363acde4ae7de0cb2867b75))

## [0.3.13](https://github.com/damacus/med-tracker/compare/v0.3.12...v0.3.13) (2026-02-28)


### Features

* **version:** dashboard version footer ([#855](https://github.com/damacus/med-tracker/issues/855)) ([95d7ef3](https://github.com/damacus/med-tracker/commit/95d7ef3b866ebb92e154595011e89c8658e28b7b))

## [0.3.12](https://github.com/damacus/med-tracker/compare/v0.3.11...v0.3.12) (2026-02-27)


### Features

* implement Material Design 3 semantic color roles and standardize components ([#845](https://github.com/damacus/med-tracker/issues/845)) ([f903d26](https://github.com/damacus/med-tracker/commit/f903d261ec6ffdf11d7dfc99927898227ca6b584))
* PWA push notifications for medication reminders ([#847](https://github.com/damacus/med-tracker/issues/847)) ([449133d](https://github.com/damacus/med-tracker/commit/449133da7d287ce1af9e1248a70b5271bbc7c3c4))
* standardize modal system and remove Beads tracking ([#848](https://github.com/damacus/med-tracker/issues/848)) ([112f034](https://github.com/damacus/med-tracker/commit/112f034bfac042211e5976648a0556408fa4a284))


### Bug Fixes

* show medications to carers/parents based on location membership ([#853](https://github.com/damacus/med-tracker/issues/853)) ([0a55bb7](https://github.com/damacus/med-tracker/commit/0a55bb786e88867001dafd5c8bbe9790854b69dd))
* standardize icon sizing to numeric size parameter (closes [#675](https://github.com/damacus/med-tracker/issues/675)) ([#854](https://github.com/damacus/med-tracker/issues/854)) ([1c05bac](https://github.com/damacus/med-tracker/commit/1c05bacfcbe0f772aa85ad68519a892f68f38d2d))

## [0.3.11](https://github.com/damacus/med-tracker/compare/v0.3.10...v0.3.11) (2026-02-26)


### Bug Fixes

* **fonts:** Self-host fonts ([#843](https://github.com/damacus/med-tracker/issues/843)) ([6143daa](https://github.com/damacus/med-tracker/commit/6143daabc77fa7b8e2cb6241fbd314cdb06a3cd4))

## [0.3.10](https://github.com/damacus/med-tracker/compare/v0.3.9...v0.3.10) (2026-02-26)


### Features

* add edit/update workflow for person medicines ([#836](https://github.com/damacus/med-tracker/issues/836)) ([3c21e9a](https://github.com/damacus/med-tracker/commit/3c21e9aed1cb5e2f4e6985b0a24609a955e52b09))
* rename medicines to medications and prescriptions to schedules ([#840](https://github.com/damacus/med-tracker/issues/840)) ([a09492c](https://github.com/damacus/med-tracker/commit/a09492cf8ecc353c19c423d7fb77c774f0c181fe))

## [0.3.9](https://github.com/damacus/med-tracker/compare/v0.3.8...v0.3.9) (2026-02-25)


### Features

* improve passkey security and refactor authentication views ([#835](https://github.com/damacus/med-tracker/issues/835)) ([f2ac76b](https://github.com/damacus/med-tracker/commit/f2ac76b59bc722c03512252916a63d035aed5f85))
* standardize icon usage and integrate reorder workflow ([#833](https://github.com/damacus/med-tracker/issues/833)) ([cc61369](https://github.com/damacus/med-tracker/commit/cc61369c7087397e5f3da7a403016eec36487e73))

## [0.3.8](https://github.com/damacus/med-tracker/compare/v0.3.7...v0.3.8) (2026-02-25)


### Features

* add default 'Home' location ([#550](https://github.com/damacus/med-tracker/issues/550)) ([cd3cfbe](https://github.com/damacus/med-tracker/commit/cd3cfbe2c0837b9527989b68c244f74a9c580953))
* auto-link parent-created child profiles as dependents ([#548](https://github.com/damacus/med-tracker/issues/548)) ([61b6da0](https://github.com/damacus/med-tracker/commit/61b6da056b6c0a154ffe9699fa81f388d0a917c2))
* make dashboard greeting time-aware with i18n support ([#549](https://github.com/damacus/med-tracker/issues/549)) ([0717add](https://github.com/damacus/med-tracker/commit/0717add8dcd703a155fd94cb561efa0e56f13ea7))


### Bug Fixes

* hide add medicine when unauthorized and allow parent create ([#546](https://github.com/damacus/med-tracker/issues/546)) ([4398e5a](https://github.com/damacus/med-tracker/commit/4398e5aa541e1fba6a8893bcba017453651007c0))
* replace hardcoded next dose badge with real scheduled times ([#552](https://github.com/damacus/med-tracker/issues/552)) ([893452d](https://github.com/damacus/med-tracker/commit/893452d9e992e79d60a3643c7f197265d5e1dadd))

## [0.3.7](https://github.com/damacus/med-tracker/compare/v0.3.6...v0.3.7) (2026-02-24)


### Features

* add Irish (Gaeilge) translations and stock forecasting with refill inventory ([#542](https://github.com/damacus/med-tracker/issues/542)) ([20df6f2](https://github.com/damacus/med-tracker/commit/20df6f2260479bd4849905a67c238319b8a84710))
* add location-based inventory and medicine ([9aa839d](https://github.com/damacus/med-tracker/commit/9aa839d7e1acc6ef9a5b76e084ad4c34b9de098e))
* forecast low-stock and out-of-stock dates from active prescriptions ([#539](https://github.com/damacus/med-tracker/issues/539)) ([0d8c6be](https://github.com/damacus/med-tracker/commit/0d8c6be3c3d93b6028c2209ea59e34b86e9add5a)), closes [#533](https://github.com/damacus/med-tracker/issues/533)
* **i18n:** add complete Irish (Gaeilge) translation file with 402 keys ([20df6f2](https://github.com/damacus/med-tracker/commit/20df6f2260479bd4849905a67c238319b8a84710))
* medicine refill modal with restock audit trail ([#538](https://github.com/damacus/med-tracker/issues/538)) ([#541](https://github.com/damacus/med-tracker/issues/541)) ([cbd2cbd](https://github.com/damacus/med-tracker/commit/cbd2cbdad5d15a61e41cdf0e77695e85d4b9a3e0))

## [0.3.6](https://github.com/damacus/med-tracker/compare/v0.3.5...v0.3.6) (2026-02-23)


### Features

* add sachet as medicine dosage unit ([#530](https://github.com/damacus/med-tracker/issues/530)) ([f1ac458](https://github.com/damacus/med-tracker/commit/f1ac458a1678cdec82e88130011c84d85b6cb542))
* Health Reports Dashboard ([#521](https://github.com/damacus/med-tracker/issues/521)) ([#532](https://github.com/damacus/med-tracker/issues/532)) ([0c74000](https://github.com/damacus/med-tracker/commit/0c740006eeefc3c3ebc44066e888ccb3511f6b2d))


### Bug Fixes

* parent access to child medicine management and ordering ([#526](https://github.com/damacus/med-tracker/issues/526)) ([56e9971](https://github.com/damacus/med-tracker/commit/56e9971976862b9b5242859d395868e8c78f553e))
* resolve next-dose badge timezone bug and add badge specs ([cfb2ee6](https://github.com/damacus/med-tracker/commit/cfb2ee66d28f12680356a8dbe3498c3aecedc605)), closes [#523](https://github.com/damacus/med-tracker/issues/523)
* standardize remaining supply semantics in dashboard and docs ([8f2062b](https://github.com/damacus/med-tracker/commit/8f2062b731c649e335722d0517ea969145b6934f))

## [0.3.5](https://github.com/damacus/med-tracker/compare/v0.3.4...v0.3.5) (2026-02-23)


### Features

* add Mailpit email sandbox and signup verification email ([#510](https://github.com/damacus/med-tracker/issues/510)) ([#518](https://github.com/damacus/med-tracker/issues/518)) ([18e167b](https://github.com/damacus/med-tracker/commit/18e167b5f0906466c9613e0bd0fc1239eb10d98f))
* **mailer:** configure production SMTP via ENV vars ([#519](https://github.com/damacus/med-tracker/issues/519)) ([d67d1c0](https://github.com/damacus/med-tracker/commit/d67d1c090274ce8e62eb1ea750d2ebed82364095))


### Bug Fixes

* **bug:** Admin column heading missing ([#516](https://github.com/damacus/med-tracker/issues/516)) ([3c990d0](https://github.com/damacus/med-tracker/commit/3c990d003bdf027a1b56c661938b653cc7f9da15))

## [0.3.4](https://github.com/damacus/med-tracker/compare/v0.3.3...v0.3.4) (2026-02-23)


### Features

* admin manual user verification ([#515](https://github.com/damacus/med-tracker/issues/515)) ([8296a97](https://github.com/damacus/med-tracker/commit/8296a9702ea55b48276336935987211a00ff1b87))


### Bug Fixes

* replace yield_content with Phlex 2.x block passthrough in breadcrumb components ([#513](https://github.com/damacus/med-tracker/issues/513)) ([0b993c4](https://github.com/damacus/med-tracker/commit/0b993c416d6c685cccce34519406872bed89dea5))

## [0.3.3](https://github.com/damacus/med-tracker/compare/v0.3.2...v0.3.3) (2026-02-22)


### Features

* enhance security, PWA installability, and CI asset reliability ([6aa9784](https://github.com/damacus/med-tracker/commit/6aa9784a7c8fc0620fb1e598eb273ba470aeac36))


### Bug Fixes

* (ui) Standardize Form Inputs to RubyUI ([#508](https://github.com/damacus/med-tracker/issues/508)) ([1eb4ae8](https://github.com/damacus/med-tracker/commit/1eb4ae88c5948c800c97c728724aaf8080fef9ed))
* PWA not installable — add manifest link tag and worker-src CSP ([#504](https://github.com/damacus/med-tracker/issues/504)) ([6aa9784](https://github.com/damacus/med-tracker/commit/6aa9784a7c8fc0620fb1e598eb273ba470aeac36))

## [0.3.2](https://github.com/damacus/med-tracker/compare/v0.3.1...v0.3.2) (2026-02-20)


### Bug Fixes

* PWA not installable — add manifest link tag and worker-src CSP ([#502](https://github.com/damacus/med-tracker/issues/502)) ([cd1256a](https://github.com/damacus/med-tracker/commit/cd1256ae79f8336e54b106dd98a472d373414964))

## [0.3.1](https://github.com/damacus/med-tracker/compare/v0.3.0...v0.3.1) (2026-02-20)


### Bug Fixes

* chain docker build from release-please workflow ([#496](https://github.com/damacus/med-tracker/issues/496)) ([41dd510](https://github.com/damacus/med-tracker/commit/41dd51025fcef3aee2ebe0ff91473cd1eb5805ab))

## [0.3.0](https://github.com/damacus/med-tracker/compare/v0.2.8...v0.3.0) (2026-02-20)


### ⚠ BREAKING CHANGES

* **auth:** Person type simplified from 7 types to 3 (adult, minor, dependent_adult)

### Features

* add authentication translations for es, cy, and pt ([#457](https://github.com/damacus/med-tracker/issues/457)) ([fbde3bd](https://github.com/damacus/med-tracker/commit/fbde3bd35e895c01cb4f2d6bd3c1df055a4946d5))
* add component tests and keyboard navigation improvements ([542fc4c](https://github.com/damacus/med-tracker/commit/542fc4cd1963c57221121cefb3536438b4d23bba))
* add i18n for form components and dashboard actions ([2896c4c](https://github.com/damacus/med-tracker/commit/2896c4cbd2931cd7cf8fc14e6dc7a43a3444f1c5))
* add i18n for person medicine components ([c32a073](https://github.com/damacus/med-tracker/commit/c32a073e3a397331ee2e2a74b3807ee38a0d413f))
* add i18n translations for navigation components ([480cbcf](https://github.com/damacus/med-tracker/commit/480cbcfa7446aeb58cc4e690a5ca2affe708443f))
* add medicine lookup tests for MLKP-015 ([#479](https://github.com/damacus/med-tracker/issues/479)) ([d2914e3](https://github.com/damacus/med-tracker/commit/d2914e32ac37dc98fdf5243a6c1a7ca8a0352f95))
* Add OpenTelemetry OTLP exporter and HTTP metrics instrumentation ([#194](https://github.com/damacus/med-tracker/issues/194)) ([74e4ad9](https://github.com/damacus/med-tracker/commit/74e4ad9f56bff9274143294139c33b62b90fb2cb))
* add optimistic UI updates for take medicine buttons [UI-010] ([1e639b7](https://github.com/damacus/med-tracker/commit/1e639b7a4c8a62d44e966dbc19de52773adbfa1b))
* add passkey/WebAuthn authentication support ([#398](https://github.com/damacus/med-tracker/issues/398)) ([4f5744a](https://github.com/damacus/med-tracker/commit/4f5744ac7d302dcab72253ca7b3973c9282d62c2))
* add Quantity column to dashboard Medication Schedule ([#444](https://github.com/damacus/med-tracker/issues/444)) ([b7b7c2f](https://github.com/damacus/med-tracker/commit/b7b7c2f07ea555bcc2cffcffd02119a74d168527))
* add timing restriction enforcement to prescription cards ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* add toast notifications for async take medicine actions [UI-023] ([3880412](https://github.com/damacus/med-tracker/commit/3880412b4d3651b28049193c74ef88e61b886dc0))
* **admin:** add user management controller ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* Audit trail ([#137](https://github.com/damacus/med-tracker/issues/137)) ([edf5882](https://github.com/damacus/med-tracker/commit/edf58826a2585d3c924190ae1ec9d606cf8a1ac3))
* **audit:** implement AUDIT-013 and AUDIT-014 features ([#175](https://github.com/damacus/med-tracker/issues/175)) ([39d9b3b](https://github.com/damacus/med-tracker/commit/39d9b3b730941fe6c57ef358a95e828c9201c1fc))
* **auth:** add passkeys-rails for passwordless authentication ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** add Pundit authorisation and passkey authentication ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** add Pundit authorisation framework ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** implement Rodauth authentication with Google OAuth support ([#172](https://github.com/damacus/med-tracker/issues/172)) ([fce0332](https://github.com/damacus/med-tracker/commit/fce03325008e1357038c103c889d30ffab987c6e))
* **auth:** implement Rodauth signup with capacity-based carer validation ([#164](https://github.com/damacus/med-tracker/issues/164)) ([38009c5](https://github.com/damacus/med-tracker/commit/38009c5c5e403e4ae905f977cc3e9525f9f63cdf))
* **auth:** implement role-based authorisation policies ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **carer:** implement relationship reactivation (CARER-015) ([#171](https://github.com/damacus/med-tracker/issues/171)) ([809890d](https://github.com/damacus/med-tracker/commit/809890d1ccdbc3ba8ef779e3b4ec7bcb2771ad35))
* complete admin interface with dashboard, user crud, and search ([#104](https://github.com/damacus/med-tracker/issues/104)) ([7a21a51](https://github.com/damacus/med-tracker/commit/7a21a51f72d0909a1caf65335c94eedb5c22ea66))
* complete authorization implementation for medication tracking ([#101](https://github.com/damacus/med-tracker/issues/101)) ([28d6711](https://github.com/damacus/med-tracker/commit/28d6711f813aed393a38cda352bf2c4d744eb186))
* consolidate action buttons in card footers ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* **dashboard:** Finalize Family Dashboard implementation ([2334dcc](https://github.com/damacus/med-tracker/commit/2334dcc23b523d85d7a660f31b32a6288211e869))
* **dashboard:** Finalize Unified Family Dashboard with full test compatibility ([a204000](https://github.com/damacus/med-tracker/commit/a2040006fb85e1ab9ea5f3addf7e796b51df21b5))
* **dashboard:** Implement dashboard view components and translations ([0095dec](https://github.com/damacus/med-tracker/commit/0095dec46cab5d5928c6e56bf2a2844981679745))
* **dashboard:** Implement FamilyDashboard::ScheduleQuery ([35a15e3](https://github.com/damacus/med-tracker/commit/35a15e338a8ad52e788dd909658dd740d47014be))
* **dashboard:** Implementation of Family Dashboard ([665c1e9](https://github.com/damacus/med-tracker/commit/665c1e9c1cdba5d24d124471216f1304fba9a21e))
* **dashboard:** Improve ScheduleQuery with actual upcoming dose logic ([42b75b2](https://github.com/damacus/med-tracker/commit/42b75b25754be6d0b0444ef76cba2ed60167d1b3))
* disable take button when on cooldown or out of stock ([59735e3](https://github.com/damacus/med-tracker/commit/59735e3d8d4caf9a66d705c79db927be315e7acf))
* **docs:** Update documentation ([#440](https://github.com/damacus/med-tracker/issues/440)) ([9eb6c18](https://github.com/damacus/med-tracker/commit/9eb6c18cd44f4c788679bcbab96581445bef333b))
* **domain:** simplify person_type model ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* Enable self-management of OTC medicines and admin user creation with Rodauth accounts ([#176](https://github.com/damacus/med-tracker/issues/176)) ([b9519d8](https://github.com/damacus/med-tracker/commit/b9519d86ff72fcd31ce0921a93e52303133cbb7e))
* extract timing restrictions logic into reusable concern ([#129](https://github.com/damacus/med-tracker/issues/129)) ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* i18n translations for hardcoded strings across components ([#484](https://github.com/damacus/med-tracker/issues/484)) ([825cad9](https://github.com/damacus/med-tracker/commit/825cad92244bafea0826edab1c3b4e675f58e255))
* implement comprehensive authorization system with Pundit and passkey authentication ([#76](https://github.com/damacus/med-tracker/issues/76)) ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* implement ECS logging format for production observability ([fd77f01](https://github.com/damacus/med-tracker/commit/fd77f014eff511e801754721ad0ae8d6a58d3ee3))
* implement medicine stock tracking and visibility ([6db5f17](https://github.com/damacus/med-tracker/commit/6db5f17b4daab3ce2dded1b7a07566dba48397dd))
* implement NHS dm+d medicine search (MLKP-001) ([#486](https://github.com/damacus/med-tracker/issues/486)) ([28cafee](https://github.com/damacus/med-tracker/commit/28cafee3af85b8d07fa329f6c6f33150530f0cdb))
* Implement user invitation system (INVITE-001, INVITE-002) ([#226](https://github.com/damacus/med-tracker/issues/226)) ([4d5fe62](https://github.com/damacus/med-tracker/commit/4d5fe6208b5eac7e6a9810edfcf5e244907ea239))
* improve form validation feedback with inline errors [UI-015] ([69d452b](https://github.com/damacus/med-tracker/commit/69d452b53f379c02534c03cff786c28e3ef45312))
* improve people page navigation and carer assignment ([#206](https://github.com/damacus/med-tracker/issues/206)) ([a79026e](https://github.com/damacus/med-tracker/commit/a79026e0252bac002ab09ca823038a4ad8759e0d))
* Improve prescription form selects and calendar picker ([#184](https://github.com/damacus/med-tracker/issues/184)) ([8b4a448](https://github.com/damacus/med-tracker/commit/8b4a4482acc9f81fb09d9c6288aa6b44f4e1557d))
* **medications:** add non-prescription medication support ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* medicine/user seeding and invite-only sign-up ([#485](https://github.com/damacus/med-tracker/issues/485)) ([fb6e8e4](https://github.com/damacus/med-tracker/commit/fb6e8e4f155fe1926436189be928a7882afc0289))
* move countdown display to prominent notice section ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* OpenTelemetry observability ([#170](https://github.com/damacus/med-tracker/issues/170)) ([563b54b](https://github.com/damacus/med-tracker/commit/563b54bb76be3405a2199314034dcb4e56678fcc))
* Premium Wellness Portal aesthetic ([497e5f6](https://github.com/damacus/med-tracker/commit/497e5f621af2196bc1a62dd99c751e4b3c670e95))
* reorganise person page layout ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* replace Google OAuth with generic OIDC provider support ([#472](https://github.com/damacus/med-tracker/issues/472)) ([20a8892](https://github.com/damacus/med-tracker/commit/20a8892e2e35ff2e60116cdf209d0626b3854a6e))
* return to previous page after form submission [UI-008] ([6f33523](https://github.com/damacus/med-tracker/commit/6f33523f7ea16d4519cf0bd702e88845c7dc3732))
* scrub sensitive data from OpenTelemetry traces [OTEL-014] ([#438](https://github.com/damacus/med-tracker/issues/438)) ([428524a](https://github.com/damacus/med-tracker/commit/428524a2bf37fef4156bfdc418ff8f40a02dcb5a))
* **security:** comprehensive security hardening pass ([#173](https://github.com/damacus/med-tracker/issues/173)) ([097776c](https://github.com/damacus/med-tracker/commit/097776cb0f986b7b1dfc53bc8436430d0dac5e79))
* Simplify and refactor database schema ([#9](https://github.com/damacus/med-tracker/issues/9)) ([3aab84f](https://github.com/damacus/med-tracker/commit/3aab84f93a81817e0530d6e2b6c01f246adaf6ce))
* **ui:** add authorisation-aware UI components ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **ui:** Standardize forms with RubyUI components and optimize mobile dashboard ([#186](https://github.com/damacus/med-tracker/issues/186)) ([e07d66c](https://github.com/damacus/med-tracker/commit/e07d66cc8309dc50215fad40f3ffd975cba237be))
* update coding-agent workflow to use Beads (bd) ([f795593](https://github.com/damacus/med-tracker/commit/f795593d68e8aadc684564a762c4f79101e21804))
* User Management ([#148](https://github.com/damacus/med-tracker/issues/148)) ([27aac4c](https://github.com/damacus/med-tracker/commit/27aac4c3381707d9af6c9c27eafcdb6e3b3aeb6c))


### Bug Fixes

* add 44px minimum touch targets to bottom nav ([#419](https://github.com/damacus/med-tracker/issues/419)) ([7478f53](https://github.com/damacus/med-tracker/commit/7478f53b529569a1e1e3302618597dabecf9d5b1))
* add min-h-[24px] to desktop nav links for WCAG 2.5.8 compliance ([#435](https://github.com/damacus/med-tracker/issues/435)) ([770f011](https://github.com/damacus/med-tracker/commit/770f011ce434953ccbb4b27dbfa28957b19bd73a))
* add min-h-[24px] to dose counter badge for WCAG 2.5.8 compliance ([#434](https://github.com/damacus/med-tracker/issues/434)) ([207d566](https://github.com/damacus/med-tracker/commit/207d5667357cf4bb01f5231275a7540f1ea09ec4))
* add min-w-[80px] to card footer Take buttons for visual stability ([#437](https://github.com/damacus/med-tracker/issues/437)) ([9681deb](https://github.com/damacus/med-tracker/commit/9681debfe8c67974efd1c2d4674f48b9341a9bc5))
* add OCI annotations for GHCR package metadata ([#465](https://github.com/damacus/med-tracker/issues/465)) ([4690b7a](https://github.com/damacus/med-tracker/commit/4690b7a97d3acf1da4fbcff286570fd467372ff4))
* add Phlex::Rails::Helpers::T to components for i18n support ([599b1af](https://github.com/damacus/med-tracker/commit/599b1afa9b0360bc42f051affeb7dc43997db28c))
* add space between dosage amount and unit for consistency ([#430](https://github.com/damacus/med-tracker/issues/430)) ([f7825ac](https://github.com/damacus/med-tracker/commit/f7825ac0bf39f183905417be0d7e4b774b78dad7))
* Add tests ([#20](https://github.com/damacus/med-tracker/issues/20)) ([b72cb79](https://github.com/damacus/med-tracker/commit/b72cb7959700326eba247618ff81ab0fc75dcf4b))
* align DashboardPresenter with Prescription.active scope and add nil guards ([#483](https://github.com/damacus/med-tracker/issues/483)) ([758a774](https://github.com/damacus/med-tracker/commit/758a7744cb34ad8c5e1279c935b066736bbf71b9))
* align DashboardPresenter with Prescription.active scope, add guard clauses, and fix A11Y lang attribute ([#481](https://github.com/damacus/med-tracker/issues/481)) ([b9538b4](https://github.com/damacus/med-tracker/commit/b9538b44da5540f2f37e47f8645c92259bf81bb3))
* apply subordinate outline style to all destructive trigger buttons ([#423](https://github.com/damacus/med-tracker/issues/423)) ([064ff87](https://github.com/damacus/med-tracker/commit/064ff87f1bbe25641af252ade897b0407c9e1f39))
* **auth:** fix critical authorisation policy bugs ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** resolve authorization test failures and fixture issues ([#102](https://github.com/damacus/med-tracker/issues/102)) ([2068e37](https://github.com/damacus/med-tracker/commit/2068e37d84dd6df01ec7b6539982d7afdc3767ac))
* BD tidy ([#470](https://github.com/damacus/med-tracker/issues/470)) ([b179c32](https://github.com/damacus/med-tracker/commit/b179c32f5b0e19cbc3ef745a3c496537f52499a2))
* clean UI audit folder ([32dd40e](https://github.com/damacus/med-tracker/commit/32dd40e3669d989b569d3e19e871e8d85f5058b8))
* clear fixture medication_takes to prevent cooldown interference in specs ([654fa20](https://github.com/damacus/med-tracker/commit/654fa2040e0930b5c0443046647a63772669c3fe))
* correct heading hierarchy for screen reader accessibility (A11Y-012) ([#199](https://github.com/damacus/med-tracker/issues/199)) ([9c47315](https://github.com/damacus/med-tracker/commit/9c47315feb324f0243474222a2e6a8eafa336591))
* correct stock tracking tests to use existing medicine ([bafa5f0](https://github.com/damacus/med-tracker/commit/bafa5f0754d64cbe2beb74c892da65d301efa3ab))
* dashboard widget layout and spacing issues ([#489](https://github.com/damacus/med-tracker/issues/489)) ([73d3deb](https://github.com/damacus/med-tracker/commit/73d3deb9fb98a018313171528e641a7e9b9f29d1))
* **dashboard:** replace raw timestamp with contextual subtitle ([fa8552f](https://github.com/damacus/med-tracker/commit/fa8552fbee26b3411e158d95ab24045e3795a0f7))
* **deps:** update playwright monorepo to v1.56.1 ([#77](https://github.com/damacus/med-tracker/issues/77)) ([4583160](https://github.com/damacus/med-tracker/commit/4583160897f439cfbc290d8a42b7ba4235e98dd8))
* **deps:** update playwright monorepo to v1.57.0 ([#153](https://github.com/damacus/med-tracker/issues/153)) ([d8dd871](https://github.com/damacus/med-tracker/commit/d8dd8719d16ba59ccd11a05b40e8ee4bdd7b1005))
* **deps:** update playwright monorepo to v1.58.0 ([#393](https://github.com/damacus/med-tracker/issues/393)) ([9d8cce1](https://github.com/damacus/med-tracker/commit/9d8cce1d65b88261c9daff218a0438340233a242))
* **deps:** update playwright monorepo to v1.58.1 ([#401](https://github.com/damacus/med-tracker/issues/401)) ([d56d0a4](https://github.com/damacus/med-tracker/commit/d56d0a4a8c6bf65845daf2a8e776e035d1365067))
* **deps:** update playwright monorepo to v1.58.2 ([#424](https://github.com/damacus/med-tracker/issues/424)) ([02ae409](https://github.com/damacus/med-tracker/commit/02ae40914d0f322f4d1975510fe83cd514d217cd))
* disable Rails/SkipsModelValidations for atomic stock updates ([bc20cb0](https://github.com/damacus/med-tracker/commit/bc20cb012ad57ffd4189ebf424e43219a0dcdf01))
* display correct dosage unit instead of hardcoded ml ([#421](https://github.com/damacus/med-tracker/issues/421)) ([61b778e](https://github.com/damacus/med-tracker/commit/61b778ee01d7ea21264e6e24addf4eab94c1c699))
* enforce OIDC redirect URI validation (OIDC-SEC-010) ([#477](https://github.com/damacus/med-tracker/issues/477)) ([3f0a051](https://github.com/damacus/med-tracker/commit/3f0a0515fb1937b824cf6ffcc8afcef0d9156515))
* enhance OIDC security validation for SEC-009 and SEC-010 ([#475](https://github.com/damacus/med-tracker/issues/475)) ([7eab489](https://github.com/damacus/med-tracker/commit/7eab489d2f46cd122ff045b33789c48956c6fee1))
* guard EcsLogging::Logger for asset precompilation ([#391](https://github.com/damacus/med-tracker/issues/391)) ([5ff5bc7](https://github.com/damacus/med-tracker/commit/5ff5bc710f54735909615e2f1fd790f9f8a2dab8))
* improve mobile button styling and layout ([#392](https://github.com/damacus/med-tracker/issues/392)) ([4874155](https://github.com/damacus/med-tracker/commit/4874155a1c6c149633896230d0dbc8b25fd54ab4))
* iterate through bug fixes and policy improvements ([#492](https://github.com/damacus/med-tracker/issues/492)) ([bb75797](https://github.com/damacus/med-tracker/commit/bb7579768e1782ad6dde58836589d25a8be6f4c0))
* mark OIDC accounts as verified to prevent hijacking (OIDC-SEC-011) ([#476](https://github.com/damacus/med-tracker/issues/476)) ([d40938a](https://github.com/damacus/med-tracker/commit/d40938a018435c66ec0d887e2254992eab9724cc))
* MedicationTakePolicy handles person_medicine-based takes ([#474](https://github.com/damacus/med-tracker/issues/474)) ([2609fa7](https://github.com/damacus/med-tracker/commit/2609fa76d461af7468da1f5841858cdd892f82db))
* Person medicine policy ([#99](https://github.com/damacus/med-tracker/issues/99)) ([380d99f](https://github.com/damacus/med-tracker/commit/380d99fc2b64ad2ec2bea1534df7767046b01535))
* properly implement i18n support for components ([9baac95](https://github.com/damacus/med-tracker/commit/9baac95839b7bd2802b2b6f9812468ee18bdca50))
* redesign mobile hamburger menu as slide-out drawer ([#439](https://github.com/damacus/med-tracker/issues/439)) ([2f7370c](https://github.com/damacus/med-tracker/commit/2f7370c4c60db3b6ff9da0c5efa5555db8095deb))
* reduce Delete button prominence on prescription cards ([#422](https://github.com/damacus/med-tracker/issues/422)) ([231042d](https://github.com/damacus/med-tracker/commit/231042dc00cff3441a2c0484f2a395a3ccb7242d))
* reduce Delete button visual weight on dashboard ([#417](https://github.com/damacus/med-tracker/issues/417)) ([cbb9835](https://github.com/damacus/med-tracker/commit/cbb98357424bf838d1f53b3b7e2a4c0d49829aae))
* remove decimal places from all dosage displays ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* remove deprecated phlex-rails helpers method usage ([#473](https://github.com/damacus/med-tracker/issues/473)) ([87b2559](https://github.com/damacus/med-tracker/commit/87b255995256b1fd038f0edd069516a53172f9c6))
* remove duplicate flash on login page (keep inline, suppress global) ([#413](https://github.com/damacus/med-tracker/issues/413)) ([4269349](https://github.com/damacus/med-tracker/commit/426934961a6aeae16393ee5803ef2d46e02dae3e))
* remove markdown linting from pre-push hook ([8d255b0](https://github.com/damacus/med-tracker/commit/8d255b02ec868d5527d84f169d908ba67b9064f4))
* remove redundant Current Supply card from medicine show ([#418](https://github.com/damacus/med-tracker/issues/418)) ([1068c99](https://github.com/damacus/med-tracker/commit/1068c99b4bbb4ac93b11963c01bde9c4fe4786c3))
* remove redundant Success/Error titles from flash messages ([#411](https://github.com/damacus/med-tracker/issues/411)) ([d6f6960](https://github.com/damacus/med-tracker/commit/d6f69605f12ce997af41615291afce9f5ecc918c))
* remove stale PID file before starting Rails server in dev ([#388](https://github.com/damacus/med-tracker/issues/388)) ([e32e17b](https://github.com/damacus/med-tracker/commit/e32e17bb63650c0223380db6c417a3590c6938b9))
* replace inline styles with CSS classes for CSP compliance ([#478](https://github.com/damacus/med-tracker/issues/478)) ([4accdd9](https://github.com/damacus/med-tracker/commit/4accdd951042e06ce45f9e1d81b0c014dc5b3ee6))
* replace raw CSS button classes with RubyUI Link variants in dashboard ([#433](https://github.com/damacus/med-tracker/issues/433)) ([f57b372](https://github.com/damacus/med-tracker/commit/f57b3725a1d2e037046694ebc86d78498832895d))
* resolve merge conflicts in audit logs components and specs ([#182](https://github.com/damacus/med-tracker/issues/182)) ([1c20380](https://github.com/damacus/med-tracker/commit/1c20380f37b93134757ce7cb0aa7ca25fe0e9195))
* resolve RuboCop offenses and add comprehensive pre-push lefthook ([3a72d2d](https://github.com/damacus/med-tracker/commit/3a72d2d86b0c6780792ed982f8682710a2054fa1))
* resolve RuboCop offenses in dashboard components ([60863f0](https://github.com/damacus/med-tracker/commit/60863f0d0e0348478709b6ebe734fb18da13e5f2))
* resolve stale PID file crash on dev container startup ([fa1f80c](https://github.com/damacus/med-tracker/commit/fa1f80c182e970e7d80c841a500288d4d1d0a093))
* revert redirect_back_or_to for create actions and admin controllers ([e93e525](https://github.com/damacus/med-tracker/commit/e93e52540fccfc49156d2e07ac0bf9e9eb9e65b5))
* **security:** change default user role from administrator to parent ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* stabilise flaky audit_logs rate limiting spec with freeze_time ([#488](https://github.com/damacus/med-tracker/issues/488)) ([497e5f6](https://github.com/damacus/med-tracker/commit/497e5f621af2196bc1a62dd99c751e4b3c670e95))
* standardize medicine icon color to violet across medication cards ([#436](https://github.com/damacus/med-tracker/issues/436)) ([c6b5f21](https://github.com/damacus/med-tracker/commit/c6b5f21036334d653b4f92e8eb31fed1f35e4dc6))
* standardize Take button size to :md across medication cards ([#432](https://github.com/damacus/med-tracker/issues/432)) ([678b307](https://github.com/damacus/med-tracker/commit/678b3070d39804627f026a9ad55115b1065eb4d8))
* **tests:** Fix foreign key violations in fixtures by loading all dependencies ([183858d](https://github.com/damacus/med-tracker/commit/183858d383d13120971278306bf47c7140c53763))
* UI quick fixes batch - accessibility, consistency, and cleanup ([#425](https://github.com/damacus/med-tracker/issues/425)) ([2df3672](https://github.com/damacus/med-tracker/commit/2df367234efbfec0898e2d62c6d28900332fab88))
* **ui:** Restore i18n and fix tests after aesthetic overhaul ([#490](https://github.com/damacus/med-tracker/issues/490)) ([c753053](https://github.com/damacus/med-tracker/commit/c75305320fed4fe9c539f011c66601b2ed6430c1))
* update AlertDialog cancel buttons to use Button component ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* update tagging strategy to standard semver ([#494](https://github.com/damacus/med-tracker/issues/494)) ([0cb2c97](https://github.com/damacus/med-tracker/commit/0cb2c97fe783ec49daf43b6db8e7217e68e0ffb3))
* use amber/warning styling for countdown notices distinct from notes ([#431](https://github.com/damacus/med-tracker/issues/431)) ([00b2503](https://github.com/damacus/med-tracker/commit/00b250336ce88d86d2cf7ef2c5ec4a9b294afef2))
* use blank? instead of unless present? in medication_take ([a725912](https://github.com/damacus/med-tracker/commit/a7259121f3c9c5f6459e057e881ae53b491e3882))
* use named subject and fix line length in medicine spec ([74ba483](https://github.com/damacus/med-tracker/commit/74ba4839b75539df9c0fc150df5e542b13190570))
* use notice flash for login redirect instead of error ([#416](https://github.com/damacus/med-tracker/issues/416)) ([12c69e3](https://github.com/damacus/med-tracker/commit/12c69e3857b1bd8854d88a6d58aff103fd312b09))
* use policy_scope(Medicine) in PersonMedicinesController ([#471](https://github.com/damacus/med-tracker/issues/471)) ([187fef2](https://github.com/damacus/med-tracker/commit/187fef29aae827a443146a4cc58e27b60b6671ec))
* use RubyUI::Badge for Needs Carer badge instead of inline styles ([#420](https://github.com/damacus/med-tracker/issues/420)) ([b7578bc](https://github.com/damacus/med-tracker/commit/b7578bcf2d7742889ca7aa2957d34829c178ec41))
* use warning variant for 2FA setup notice instead of success ([#415](https://github.com/damacus/med-tracker/issues/415)) ([81ab60f](https://github.com/damacus/med-tracker/commit/81ab60fd4e1c06aea29872b23149d5d926a8a1ac))


### Performance Improvements

* pre-load today's medication takes to fix N+1 queries in card views ([#482](https://github.com/damacus/med-tracker/issues/482)) ([6916540](https://github.com/damacus/med-tracker/commit/6916540cb421a717a0fcb06c283d897410bc4d68))
* reduce test suite runtime by 19% ([#455](https://github.com/damacus/med-tracker/issues/455)) ([e4ff77e](https://github.com/damacus/med-tracker/commit/e4ff77e6a671a4b22590aa569c828825d6b8063d))

## [0.2.8](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.7...med-tracker/v0.2.8) (2026-02-20)


### Bug Fixes

* iterate through bug fixes and policy improvements ([#492](https://github.com/damacus/med-tracker/issues/492)) ([bb75797](https://github.com/damacus/med-tracker/commit/bb7579768e1782ad6dde58836589d25a8be6f4c0))

## [0.2.7](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.6...med-tracker/v0.2.7) (2026-02-19)


### Bug Fixes

* **ui:** Restore i18n and fix tests after aesthetic overhaul ([#490](https://github.com/damacus/med-tracker/issues/490)) ([c753053](https://github.com/damacus/med-tracker/commit/c75305320fed4fe9c539f011c66601b2ed6430c1))

## [0.2.6](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.5...med-tracker/v0.2.6) (2026-02-19)


### Features

* add medicine lookup tests for MLKP-015 ([#479](https://github.com/damacus/med-tracker/issues/479)) ([d2914e3](https://github.com/damacus/med-tracker/commit/d2914e32ac37dc98fdf5243a6c1a7ca8a0352f95))
* i18n translations for hardcoded strings across components ([#484](https://github.com/damacus/med-tracker/issues/484)) ([825cad9](https://github.com/damacus/med-tracker/commit/825cad92244bafea0826edab1c3b4e675f58e255))
* implement NHS dm+d medicine search (MLKP-001) ([#486](https://github.com/damacus/med-tracker/issues/486)) ([28cafee](https://github.com/damacus/med-tracker/commit/28cafee3af85b8d07fa329f6c6f33150530f0cdb))
* medicine/user seeding and invite-only sign-up ([#485](https://github.com/damacus/med-tracker/issues/485)) ([fb6e8e4](https://github.com/damacus/med-tracker/commit/fb6e8e4f155fe1926436189be928a7882afc0289))
* Premium Wellness Portal aesthetic ([497e5f6](https://github.com/damacus/med-tracker/commit/497e5f621af2196bc1a62dd99c751e4b3c670e95))


### Bug Fixes

* align DashboardPresenter with Prescription.active scope and add nil guards ([#483](https://github.com/damacus/med-tracker/issues/483)) ([758a774](https://github.com/damacus/med-tracker/commit/758a7744cb34ad8c5e1279c935b066736bbf71b9))
* align DashboardPresenter with Prescription.active scope, add guard clauses, and fix A11Y lang attribute ([#481](https://github.com/damacus/med-tracker/issues/481)) ([b9538b4](https://github.com/damacus/med-tracker/commit/b9538b44da5540f2f37e47f8645c92259bf81bb3))
* dashboard widget layout and spacing issues ([#489](https://github.com/damacus/med-tracker/issues/489)) ([73d3deb](https://github.com/damacus/med-tracker/commit/73d3deb9fb98a018313171528e641a7e9b9f29d1))
* replace inline styles with CSS classes for CSP compliance ([#478](https://github.com/damacus/med-tracker/issues/478)) ([4accdd9](https://github.com/damacus/med-tracker/commit/4accdd951042e06ce45f9e1d81b0c014dc5b3ee6))
* stabilise flaky audit_logs rate limiting spec with freeze_time ([#488](https://github.com/damacus/med-tracker/issues/488)) ([497e5f6](https://github.com/damacus/med-tracker/commit/497e5f621af2196bc1a62dd99c751e4b3c670e95))


### Performance Improvements

* pre-load today's medication takes to fix N+1 queries in card views ([#482](https://github.com/damacus/med-tracker/issues/482)) ([6916540](https://github.com/damacus/med-tracker/commit/6916540cb421a717a0fcb06c283d897410bc4d68))

## [0.2.5](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.4...med-tracker/v0.2.5) (2026-02-17)


### Features

* replace Google OAuth with generic OIDC provider support ([#472](https://github.com/damacus/med-tracker/issues/472)) ([20a8892](https://github.com/damacus/med-tracker/commit/20a8892e2e35ff2e60116cdf209d0626b3854a6e))


### Bug Fixes

* add OCI annotations for GHCR package metadata ([#465](https://github.com/damacus/med-tracker/issues/465)) ([4690b7a](https://github.com/damacus/med-tracker/commit/4690b7a97d3acf1da4fbcff286570fd467372ff4))
* BD tidy ([#470](https://github.com/damacus/med-tracker/issues/470)) ([b179c32](https://github.com/damacus/med-tracker/commit/b179c32f5b0e19cbc3ef745a3c496537f52499a2))
* enforce OIDC redirect URI validation (OIDC-SEC-010) ([#477](https://github.com/damacus/med-tracker/issues/477)) ([3f0a051](https://github.com/damacus/med-tracker/commit/3f0a0515fb1937b824cf6ffcc8afcef0d9156515))
* enhance OIDC security validation for SEC-009 and SEC-010 ([#475](https://github.com/damacus/med-tracker/issues/475)) ([7eab489](https://github.com/damacus/med-tracker/commit/7eab489d2f46cd122ff045b33789c48956c6fee1))
* mark OIDC accounts as verified to prevent hijacking (OIDC-SEC-011) ([#476](https://github.com/damacus/med-tracker/issues/476)) ([d40938a](https://github.com/damacus/med-tracker/commit/d40938a018435c66ec0d887e2254992eab9724cc))
* MedicationTakePolicy handles person_medicine-based takes ([#474](https://github.com/damacus/med-tracker/issues/474)) ([2609fa7](https://github.com/damacus/med-tracker/commit/2609fa76d461af7468da1f5841858cdd892f82db))
* remove deprecated phlex-rails helpers method usage ([#473](https://github.com/damacus/med-tracker/issues/473)) ([87b2559](https://github.com/damacus/med-tracker/commit/87b255995256b1fd038f0edd069516a53172f9c6))
* use policy_scope(Medicine) in PersonMedicinesController ([#471](https://github.com/damacus/med-tracker/issues/471)) ([187fef2](https://github.com/damacus/med-tracker/commit/187fef29aae827a443146a4cc58e27b60b6671ec))

## [0.2.4](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.3...med-tracker/v0.2.4) (2026-02-17)


### Features

* add i18n for form components and dashboard actions ([2896c4c](https://github.com/damacus/med-tracker/commit/2896c4cbd2931cd7cf8fc14e6dc7a43a3444f1c5))
* add i18n for person medicine components ([c32a073](https://github.com/damacus/med-tracker/commit/c32a073e3a397331ee2e2a74b3807ee38a0d413f))
* add i18n translations for navigation components ([480cbcf](https://github.com/damacus/med-tracker/commit/480cbcfa7446aeb58cc4e690a5ca2affe708443f))
* **dashboard:** Finalize Family Dashboard implementation ([2334dcc](https://github.com/damacus/med-tracker/commit/2334dcc23b523d85d7a660f31b32a6288211e869))
* **dashboard:** Finalize Unified Family Dashboard with full test compatibility ([a204000](https://github.com/damacus/med-tracker/commit/a2040006fb85e1ab9ea5f3addf7e796b51df21b5))
* **dashboard:** Implement dashboard view components and translations ([0095dec](https://github.com/damacus/med-tracker/commit/0095dec46cab5d5928c6e56bf2a2844981679745))
* **dashboard:** Implement FamilyDashboard::ScheduleQuery ([35a15e3](https://github.com/damacus/med-tracker/commit/35a15e338a8ad52e788dd909658dd740d47014be))
* **dashboard:** Implementation of Family Dashboard ([665c1e9](https://github.com/damacus/med-tracker/commit/665c1e9c1cdba5d24d124471216f1304fba9a21e))
* **dashboard:** Improve ScheduleQuery with actual upcoming dose logic ([42b75b2](https://github.com/damacus/med-tracker/commit/42b75b25754be6d0b0444ef76cba2ed60167d1b3))


### Bug Fixes

* add Phlex::Rails::Helpers::T to components for i18n support ([599b1af](https://github.com/damacus/med-tracker/commit/599b1afa9b0360bc42f051affeb7dc43997db28c))
* **dashboard:** replace raw timestamp with contextual subtitle ([fa8552f](https://github.com/damacus/med-tracker/commit/fa8552fbee26b3411e158d95ab24045e3795a0f7))
* properly implement i18n support for components ([9baac95](https://github.com/damacus/med-tracker/commit/9baac95839b7bd2802b2b6f9812468ee18bdca50))
* remove markdown linting from pre-push hook ([8d255b0](https://github.com/damacus/med-tracker/commit/8d255b02ec868d5527d84f169d908ba67b9064f4))
* resolve RuboCop offenses and add comprehensive pre-push lefthook ([3a72d2d](https://github.com/damacus/med-tracker/commit/3a72d2d86b0c6780792ed982f8682710a2054fa1))
* resolve RuboCop offenses in dashboard components ([60863f0](https://github.com/damacus/med-tracker/commit/60863f0d0e0348478709b6ebe734fb18da13e5f2))
* resolve stale PID file crash on dev container startup ([fa1f80c](https://github.com/damacus/med-tracker/commit/fa1f80c182e970e7d80c841a500288d4d1d0a093))
* **tests:** Fix foreign key violations in fixtures by loading all dependencies ([183858d](https://github.com/damacus/med-tracker/commit/183858d383d13120971278306bf47c7140c53763))

## [0.2.3](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.2...med-tracker/v0.2.3) (2026-02-13)


### Features

* add authentication translations for es, cy, and pt ([#457](https://github.com/damacus/med-tracker/issues/457)) ([fbde3bd](https://github.com/damacus/med-tracker/commit/fbde3bd35e895c01cb4f2d6bd3c1df055a4946d5))
* add component tests and keyboard navigation improvements ([542fc4c](https://github.com/damacus/med-tracker/commit/542fc4cd1963c57221121cefb3536438b4d23bba))
* add optimistic UI updates for take medicine buttons [UI-010] ([1e639b7](https://github.com/damacus/med-tracker/commit/1e639b7a4c8a62d44e966dbc19de52773adbfa1b))
* add Quantity column to dashboard Medication Schedule ([#444](https://github.com/damacus/med-tracker/issues/444)) ([b7b7c2f](https://github.com/damacus/med-tracker/commit/b7b7c2f07ea555bcc2cffcffd02119a74d168527))
* add toast notifications for async take medicine actions [UI-023] ([3880412](https://github.com/damacus/med-tracker/commit/3880412b4d3651b28049193c74ef88e61b886dc0))
* disable take button when on cooldown or out of stock ([59735e3](https://github.com/damacus/med-tracker/commit/59735e3d8d4caf9a66d705c79db927be315e7acf))
* **docs:** Update documentation ([#440](https://github.com/damacus/med-tracker/issues/440)) ([9eb6c18](https://github.com/damacus/med-tracker/commit/9eb6c18cd44f4c788679bcbab96581445bef333b))
* improve form validation feedback with inline errors [UI-015] ([69d452b](https://github.com/damacus/med-tracker/commit/69d452b53f379c02534c03cff786c28e3ef45312))
* return to previous page after form submission [UI-008] ([6f33523](https://github.com/damacus/med-tracker/commit/6f33523f7ea16d4519cf0bd702e88845c7dc3732))


### Bug Fixes

* clear fixture medication_takes to prevent cooldown interference in specs ([654fa20](https://github.com/damacus/med-tracker/commit/654fa2040e0930b5c0443046647a63772669c3fe))
* revert redirect_back_or_to for create actions and admin controllers ([e93e525](https://github.com/damacus/med-tracker/commit/e93e52540fccfc49156d2e07ac0bf9e9eb9e65b5))


### Performance Improvements

* reduce test suite runtime by 19% ([#455](https://github.com/damacus/med-tracker/issues/455)) ([e4ff77e](https://github.com/damacus/med-tracker/commit/e4ff77e6a671a4b22590aa569c828825d6b8063d))

## [0.2.2](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.1...med-tracker/v0.2.2) (2026-02-09)


### Features

* add passkey/WebAuthn authentication support ([#398](https://github.com/damacus/med-tracker/issues/398)) ([4f5744a](https://github.com/damacus/med-tracker/commit/4f5744ac7d302dcab72253ca7b3973c9282d62c2))
* scrub sensitive data from OpenTelemetry traces [OTEL-014] ([#438](https://github.com/damacus/med-tracker/issues/438)) ([428524a](https://github.com/damacus/med-tracker/commit/428524a2bf37fef4156bfdc418ff8f40a02dcb5a))


### Bug Fixes

* add 44px minimum touch targets to bottom nav ([#419](https://github.com/damacus/med-tracker/issues/419)) ([7478f53](https://github.com/damacus/med-tracker/commit/7478f53b529569a1e1e3302618597dabecf9d5b1))
* add min-h-[24px] to desktop nav links for WCAG 2.5.8 compliance ([#435](https://github.com/damacus/med-tracker/issues/435)) ([770f011](https://github.com/damacus/med-tracker/commit/770f011ce434953ccbb4b27dbfa28957b19bd73a))
* add min-h-[24px] to dose counter badge for WCAG 2.5.8 compliance ([#434](https://github.com/damacus/med-tracker/issues/434)) ([207d566](https://github.com/damacus/med-tracker/commit/207d5667357cf4bb01f5231275a7540f1ea09ec4))
* add min-w-[80px] to card footer Take buttons for visual stability ([#437](https://github.com/damacus/med-tracker/issues/437)) ([9681deb](https://github.com/damacus/med-tracker/commit/9681debfe8c67974efd1c2d4674f48b9341a9bc5))
* add space between dosage amount and unit for consistency ([#430](https://github.com/damacus/med-tracker/issues/430)) ([f7825ac](https://github.com/damacus/med-tracker/commit/f7825ac0bf39f183905417be0d7e4b774b78dad7))
* apply subordinate outline style to all destructive trigger buttons ([#423](https://github.com/damacus/med-tracker/issues/423)) ([064ff87](https://github.com/damacus/med-tracker/commit/064ff87f1bbe25641af252ade897b0407c9e1f39))
* clean UI audit folder ([32dd40e](https://github.com/damacus/med-tracker/commit/32dd40e3669d989b569d3e19e871e8d85f5058b8))
* **deps:** update playwright monorepo to v1.58.1 ([#401](https://github.com/damacus/med-tracker/issues/401)) ([d56d0a4](https://github.com/damacus/med-tracker/commit/d56d0a4a8c6bf65845daf2a8e776e035d1365067))
* **deps:** update playwright monorepo to v1.58.2 ([#424](https://github.com/damacus/med-tracker/issues/424)) ([02ae409](https://github.com/damacus/med-tracker/commit/02ae40914d0f322f4d1975510fe83cd514d217cd))
* display correct dosage unit instead of hardcoded ml ([#421](https://github.com/damacus/med-tracker/issues/421)) ([61b778e](https://github.com/damacus/med-tracker/commit/61b778ee01d7ea21264e6e24addf4eab94c1c699))
* redesign mobile hamburger menu as slide-out drawer ([#439](https://github.com/damacus/med-tracker/issues/439)) ([2f7370c](https://github.com/damacus/med-tracker/commit/2f7370c4c60db3b6ff9da0c5efa5555db8095deb))
* reduce Delete button prominence on prescription cards ([#422](https://github.com/damacus/med-tracker/issues/422)) ([231042d](https://github.com/damacus/med-tracker/commit/231042dc00cff3441a2c0484f2a395a3ccb7242d))
* reduce Delete button visual weight on dashboard ([#417](https://github.com/damacus/med-tracker/issues/417)) ([cbb9835](https://github.com/damacus/med-tracker/commit/cbb98357424bf838d1f53b3b7e2a4c0d49829aae))
* remove duplicate flash on login page (keep inline, suppress global) ([#413](https://github.com/damacus/med-tracker/issues/413)) ([4269349](https://github.com/damacus/med-tracker/commit/426934961a6aeae16393ee5803ef2d46e02dae3e))
* remove redundant Current Supply card from medicine show ([#418](https://github.com/damacus/med-tracker/issues/418)) ([1068c99](https://github.com/damacus/med-tracker/commit/1068c99b4bbb4ac93b11963c01bde9c4fe4786c3))
* remove redundant Success/Error titles from flash messages ([#411](https://github.com/damacus/med-tracker/issues/411)) ([d6f6960](https://github.com/damacus/med-tracker/commit/d6f69605f12ce997af41615291afce9f5ecc918c))
* replace raw CSS button classes with RubyUI Link variants in dashboard ([#433](https://github.com/damacus/med-tracker/issues/433)) ([f57b372](https://github.com/damacus/med-tracker/commit/f57b3725a1d2e037046694ebc86d78498832895d))
* standardize medicine icon color to violet across medication cards ([#436](https://github.com/damacus/med-tracker/issues/436)) ([c6b5f21](https://github.com/damacus/med-tracker/commit/c6b5f21036334d653b4f92e8eb31fed1f35e4dc6))
* standardize Take button size to :md across medication cards ([#432](https://github.com/damacus/med-tracker/issues/432)) ([678b307](https://github.com/damacus/med-tracker/commit/678b3070d39804627f026a9ad55115b1065eb4d8))
* UI quick fixes batch - accessibility, consistency, and cleanup ([#425](https://github.com/damacus/med-tracker/issues/425)) ([2df3672](https://github.com/damacus/med-tracker/commit/2df367234efbfec0898e2d62c6d28900332fab88))
* use amber/warning styling for countdown notices distinct from notes ([#431](https://github.com/damacus/med-tracker/issues/431)) ([00b2503](https://github.com/damacus/med-tracker/commit/00b250336ce88d86d2cf7ef2c5ec4a9b294afef2))
* use notice flash for login redirect instead of error ([#416](https://github.com/damacus/med-tracker/issues/416)) ([12c69e3](https://github.com/damacus/med-tracker/commit/12c69e3857b1bd8854d88a6d58aff103fd312b09))
* use RubyUI::Badge for Needs Carer badge instead of inline styles ([#420](https://github.com/damacus/med-tracker/issues/420)) ([b7578bc](https://github.com/damacus/med-tracker/commit/b7578bcf2d7742889ca7aa2957d34829c178ec41))
* use warning variant for 2FA setup notice instead of success ([#415](https://github.com/damacus/med-tracker/issues/415)) ([81ab60f](https://github.com/damacus/med-tracker/commit/81ab60fd4e1c06aea29872b23149d5d926a8a1ac))

## [0.2.1](https://github.com/damacus/med-tracker/compare/med-tracker/v0.2.0...med-tracker/v0.2.1) (2026-01-26)


### Bug Fixes

* **deps:** update playwright monorepo to v1.58.0 ([#393](https://github.com/damacus/med-tracker/issues/393)) ([9d8cce1](https://github.com/damacus/med-tracker/commit/9d8cce1d65b88261c9daff218a0438340233a242))
* improve mobile button styling and layout ([#392](https://github.com/damacus/med-tracker/issues/392)) ([4874155](https://github.com/damacus/med-tracker/commit/4874155a1c6c149633896230d0dbc8b25fd54ab4))

## [0.2.0](https://github.com/damacus/med-tracker/compare/med-tracker-v0.1.0...med-tracker/v0.2.0) (2026-01-22)


### ⚠ BREAKING CHANGES

* **auth:** Person type simplified from 7 types to 3 (adult, minor, dependent_adult)

### Features

* Add OpenTelemetry OTLP exporter and HTTP metrics instrumentation ([#194](https://github.com/damacus/med-tracker/issues/194)) ([74e4ad9](https://github.com/damacus/med-tracker/commit/74e4ad9f56bff9274143294139c33b62b90fb2cb))
* add timing restriction enforcement to prescription cards ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* **admin:** add user management controller ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* Audit trail ([#137](https://github.com/damacus/med-tracker/issues/137)) ([edf5882](https://github.com/damacus/med-tracker/commit/edf58826a2585d3c924190ae1ec9d606cf8a1ac3))
* **audit:** implement AUDIT-013 and AUDIT-014 features ([#175](https://github.com/damacus/med-tracker/issues/175)) ([39d9b3b](https://github.com/damacus/med-tracker/commit/39d9b3b730941fe6c57ef358a95e828c9201c1fc))
* **auth:** add passkeys-rails for passwordless authentication ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** add Pundit authorisation and passkey authentication ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** add Pundit authorisation framework ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** implement Rodauth authentication with Google OAuth support ([#172](https://github.com/damacus/med-tracker/issues/172)) ([fce0332](https://github.com/damacus/med-tracker/commit/fce03325008e1357038c103c889d30ffab987c6e))
* **auth:** implement Rodauth signup with capacity-based carer validation ([#164](https://github.com/damacus/med-tracker/issues/164)) ([38009c5](https://github.com/damacus/med-tracker/commit/38009c5c5e403e4ae905f977cc3e9525f9f63cdf))
* **auth:** implement role-based authorisation policies ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **carer:** implement relationship reactivation (CARER-015) ([#171](https://github.com/damacus/med-tracker/issues/171)) ([809890d](https://github.com/damacus/med-tracker/commit/809890d1ccdbc3ba8ef779e3b4ec7bcb2771ad35))
* complete admin interface with dashboard, user crud, and search ([#104](https://github.com/damacus/med-tracker/issues/104)) ([7a21a51](https://github.com/damacus/med-tracker/commit/7a21a51f72d0909a1caf65335c94eedb5c22ea66))
* complete authorization implementation for medication tracking ([#101](https://github.com/damacus/med-tracker/issues/101)) ([28d6711](https://github.com/damacus/med-tracker/commit/28d6711f813aed393a38cda352bf2c4d744eb186))
* consolidate action buttons in card footers ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* **domain:** simplify person_type model ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* Enable self-management of OTC medicines and admin user creation with Rodauth accounts ([#176](https://github.com/damacus/med-tracker/issues/176)) ([b9519d8](https://github.com/damacus/med-tracker/commit/b9519d86ff72fcd31ce0921a93e52303133cbb7e))
* extract timing restrictions logic into reusable concern ([#129](https://github.com/damacus/med-tracker/issues/129)) ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* implement comprehensive authorization system with Pundit and passkey authentication ([#76](https://github.com/damacus/med-tracker/issues/76)) ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* implement ECS logging format for production observability ([fd77f01](https://github.com/damacus/med-tracker/commit/fd77f014eff511e801754721ad0ae8d6a58d3ee3))
* implement medicine stock tracking and visibility ([6db5f17](https://github.com/damacus/med-tracker/commit/6db5f17b4daab3ce2dded1b7a07566dba48397dd))
* Implement user invitation system (INVITE-001, INVITE-002) ([#226](https://github.com/damacus/med-tracker/issues/226)) ([4d5fe62](https://github.com/damacus/med-tracker/commit/4d5fe6208b5eac7e6a9810edfcf5e244907ea239))
* improve people page navigation and carer assignment ([#206](https://github.com/damacus/med-tracker/issues/206)) ([a79026e](https://github.com/damacus/med-tracker/commit/a79026e0252bac002ab09ca823038a4ad8759e0d))
* Improve prescription form selects and calendar picker ([#184](https://github.com/damacus/med-tracker/issues/184)) ([8b4a448](https://github.com/damacus/med-tracker/commit/8b4a4482acc9f81fb09d9c6288aa6b44f4e1557d))
* **medications:** add non-prescription medication support ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* move countdown display to prominent notice section ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* OpenTelemetry observability ([#170](https://github.com/damacus/med-tracker/issues/170)) ([563b54b](https://github.com/damacus/med-tracker/commit/563b54bb76be3405a2199314034dcb4e56678fcc))
* reorganise person page layout ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* **security:** comprehensive security hardening pass ([#173](https://github.com/damacus/med-tracker/issues/173)) ([097776c](https://github.com/damacus/med-tracker/commit/097776cb0f986b7b1dfc53bc8436430d0dac5e79))
* Simplify and refactor database schema ([#9](https://github.com/damacus/med-tracker/issues/9)) ([3aab84f](https://github.com/damacus/med-tracker/commit/3aab84f93a81817e0530d6e2b6c01f246adaf6ce))
* **ui:** add authorisation-aware UI components ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **ui:** Standardize forms with RubyUI components and optimize mobile dashboard ([#186](https://github.com/damacus/med-tracker/issues/186)) ([e07d66c](https://github.com/damacus/med-tracker/commit/e07d66cc8309dc50215fad40f3ffd975cba237be))
* update coding-agent workflow to use Beads (bd) ([f795593](https://github.com/damacus/med-tracker/commit/f795593d68e8aadc684564a762c4f79101e21804))
* User Management ([#148](https://github.com/damacus/med-tracker/issues/148)) ([27aac4c](https://github.com/damacus/med-tracker/commit/27aac4c3381707d9af6c9c27eafcdb6e3b3aeb6c))


### Bug Fixes

* Add tests ([#20](https://github.com/damacus/med-tracker/issues/20)) ([b72cb79](https://github.com/damacus/med-tracker/commit/b72cb7959700326eba247618ff81ab0fc75dcf4b))
* **auth:** fix critical authorisation policy bugs ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* **auth:** resolve authorization test failures and fixture issues ([#102](https://github.com/damacus/med-tracker/issues/102)) ([2068e37](https://github.com/damacus/med-tracker/commit/2068e37d84dd6df01ec7b6539982d7afdc3767ac))
* correct heading hierarchy for screen reader accessibility (A11Y-012) ([#199](https://github.com/damacus/med-tracker/issues/199)) ([9c47315](https://github.com/damacus/med-tracker/commit/9c47315feb324f0243474222a2e6a8eafa336591))
* correct stock tracking tests to use existing medicine ([bafa5f0](https://github.com/damacus/med-tracker/commit/bafa5f0754d64cbe2beb74c892da65d301efa3ab))
* **deps:** update playwright monorepo to v1.56.1 ([#77](https://github.com/damacus/med-tracker/issues/77)) ([4583160](https://github.com/damacus/med-tracker/commit/4583160897f439cfbc290d8a42b7ba4235e98dd8))
* **deps:** update playwright monorepo to v1.57.0 ([#153](https://github.com/damacus/med-tracker/issues/153)) ([d8dd871](https://github.com/damacus/med-tracker/commit/d8dd8719d16ba59ccd11a05b40e8ee4bdd7b1005))
* disable Rails/SkipsModelValidations for atomic stock updates ([bc20cb0](https://github.com/damacus/med-tracker/commit/bc20cb012ad57ffd4189ebf424e43219a0dcdf01))
* guard EcsLogging::Logger for asset precompilation ([#391](https://github.com/damacus/med-tracker/issues/391)) ([5ff5bc7](https://github.com/damacus/med-tracker/commit/5ff5bc710f54735909615e2f1fd790f9f8a2dab8))
* Person medicine policy ([#99](https://github.com/damacus/med-tracker/issues/99)) ([380d99f](https://github.com/damacus/med-tracker/commit/380d99fc2b64ad2ec2bea1534df7767046b01535))
* remove decimal places from all dosage displays ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* remove stale PID file before starting Rails server in dev ([#388](https://github.com/damacus/med-tracker/issues/388)) ([e32e17b](https://github.com/damacus/med-tracker/commit/e32e17bb63650c0223380db6c417a3590c6938b9))
* resolve merge conflicts in audit logs components and specs ([#182](https://github.com/damacus/med-tracker/issues/182)) ([1c20380](https://github.com/damacus/med-tracker/commit/1c20380f37b93134757ce7cb0aa7ca25fe0e9195))
* **security:** change default user role from administrator to parent ([f816104](https://github.com/damacus/med-tracker/commit/f816104a04987b788edc9b92cd854eaf2e448a01))
* update AlertDialog cancel buttons to use Button component ([a207295](https://github.com/damacus/med-tracker/commit/a207295eaaba7f659caaf225c0ce4d8fd4bee8a8))
* use blank? instead of unless present? in medication_take ([a725912](https://github.com/damacus/med-tracker/commit/a7259121f3c9c5f6459e057e881ae53b491e3882))
* use named subject and fix line length in medicine spec ([74ba483](https://github.com/damacus/med-tracker/commit/74ba4839b75539df9c0fc150df5e542b13190570))

## Changelog
