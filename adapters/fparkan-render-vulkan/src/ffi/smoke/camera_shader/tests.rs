use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_x87::X87Stack;
use std::panic::{catch_unwind, AssertUnwindSafe};

// GOG Terrain.dll / iron3d.dll, s7m9-shader-small.hex, all 12 rows.
const SMALL: &str = r#"
00000000 00000001 00000001 49cf2de5 00000000 19798220 00004203 100647e4 19c2891b 7655cefe 42c80000 00000001 ce72e710 6ef1d0fe 7b1e8f99 e1b63a42 c5981e65 00000000 4404a6e8 d0a77b10 00000000 00000000 8b34a346 6d2e6005 8c78ccb3 2ff14b71 bdeaa518 3a23ec3f efd1d1d9 74e5a660 1116f049 a85c94a0 a938e176 bdb9c28d c78aef22 9932fa6c 24bf6b67 2b1f7b8b af1321d1 22af5ba4 e23faca0 7f31a717 ebbf3250 5175c589 a3f4c190 00000000 91d47590 9b6f1909 16a322a5 6261c3a8 162c3100 f5edd672 247a767f 4918c83e 99cdaea8 ffffffff 3c88ece2 ffffffff 00000000 49cf2de4 100647e4 00000001 49cf2de4 100647e4 00000000 0000000e 42c80000 00000001 ce72e710 6ef1d0fe 7b1e8f99 e1b63a42 c5981e65 00000000 4404a6e8 100647e4 00000000 1979822e 42c80000 00000001 ce72e710 6ef1d0fe 7b1e8f99 e1b63a42 c5981e65 00000000 4404a6e8 00000017 00004003 00004003 00004003 00000000 9b6f1909 100647e4 00000180 100647e0 100647e4 00000000 00000012 42c80000 00000001 ce72e710 6ef1d0fe 7b1e8f99 e1b63a42 c5981e65 00000000 4404a6e8 100647e4 00000000 00000012 42c80000 00000001 ce72e710 6ef1d0fe 7b1e8f99 e1b63a42 c5981e65 00000000 4404a6e8 00000000 3c8800ec babababa ffffffff 0000001a
00000001 00000031 00000001 f0411007 3cd4be87 f3292b80 00004302 100647e4 140c69e7 95f80641 42c80000 00000001 833b370f 8d1d3ae9 0aa506c1 92638eea 05b162d8 00000000 4404a6e8 1907cceb 00000001 00000000 618f5e74 a2374449 952c510f 1a83bfdb ebb14739 a69ae544 0eff738b 640af530 5debf2b9 93318f80 ec7d0c62 23fc056b e5dcc1db 809c5bde d5546a0e ba3fd7d1 fa49de6a 9e052e2b e4378fdb 506b686d c542f3e2 83d6af47 0f48979f 00000000 a68fa623 01e1bbd3 55fffcf5 21bd6089 796713a1 191e8ea7 5d547b28 0c026150 f8b9d8e0 98ac484c 5ac43b48 2c2541c7 00000001 f0411007 100647e4 00000001 f0411006 100647e4 00000000 3cd4be81 42c80000 00000001 833b370f 8d1d3ae9 0aa506c1 92638eea 05b162d8 00000000 4404a6e8 100647e4 00000000 f3292b80 42c80000 00000001 833b370f 8d1d3ae9 0aa506c1 92638eea 05b162d8 00000000 4404a6e8 00000017 00004102 00004102 00004102 00000000 01e1bbd3 100647e4 00000180 100647e8 100647e4 00000000 00000018 42c80000 00000001 833b370f 8d1d3ae9 0aa506c1 92638eea 05b162d8 00000000 4404a6e8 100647e4 00000000 00000018 42c80000 00000001 833b370f 8d1d3ae9 0aa506c1 92638eea 05b162d8 00000000 4404a6e8 98ac484d 5ac4003b 00000000 2c2541c8 2c2541e3
00000002 00000010 00000001 5b90cc25 a1723b69 1d008b30 00004026 100647e4 97a436f3 6b47cc2e 42c80000 00000001 f254403a c6f93519 f1b7ef5e 7818d9a9 7cf2a83b 00000000 4404a6e8 bcb1cdbd 00000000 00000002 7258e80a 53567fac d679bd20 63f21982 281683d3 40694bc2 724fcc96 1debe3e8 44137555 ea2b0876 7caa08f3 144137d6 b40bfbb1 c824ad89 2e312d7f 8199fec5 653e58da e836fdfc 17a3aad9 883a687c 3d280e15 3d591993 84164763 00000001 27e7156f 31b0b87c 99e1c39f dd27f094 c275b905 17ee1aa8 02927c6c bd67943c 5d8a8cc7 d6955801 3fb85e86 0b31c8e5 00000000 5b90cc24 100647e4 00000001 5b90cc24 100647e4 00000000 a1723b6e 42c80000 00000001 f254403a c6f93519 f1b7ef5e 7818d9a9 7cf2a83b 00000000 4404a6e8 100647e4 00000000 1d008b3e 42c80000 00000001 f254403a c6f93519 f1b7ef5e 7818d9a9 7cf2a83b 00000000 4404a6e8 00000017 00004026 00004026 00004026 00000001 31b0b87c 100647e4 00000180 100647e4 100647e4 00000000 00000016 42c80000 00000001 f254403a c6f93519 f1b7ef5e 7818d9a9 7cf2a83b 00000000 4404a6e8 100647e4 00000000 00000016 42c80000 00000001 f254403a c6f93519 f1b7ef5e 7818d9a9 7cf2a83b 00000000 4404a6e8 d6955802 3fb8005e babababa 0b31c8e5 0b31c900
00000003 00000008 00000001 6bbe2870 00000000 cfa8e4d8 0000400b 100647e4 91dba040 332495d8 42c80000 00000001 a18513a0 381285fc 17faae3b 4c0a0d85 dee2b481 00000000 4404a6e8 dd5e9251 00000001 00000002 4c65e187 2f88a1da dae5411b 340a6971 4c30f363 8761ae8f 1d8ae52d 496147e7 8d3a13e9 4f67e007 30adff90 b810ad8c 1b855668 0af14b1e c6497501 936e7d0d c53406b4 b234aa62 27e70d7a ca7ed116 c0d21f5a f3a9368a 22ebabe4 00000001 0bd40969 5cb69e8f cbff99cf 41653cc2 7c7f898e 53009608 bf4c0982 4c2f2b7f b748c884 ffffffff c6985424 a68869d2 00000001 6bbe2870 100647e4 00000001 6bbe2870 100647e4 00000000 00000008 42c80000 00000001 a18513a0 381285fc 17faae3b 4c0a0d85 dee2b481 00000000 4404a6e8 100647e4 00000000 cfa8e4d8 42c80000 00000001 a18513a0 381285fc 17faae3b 4c0a0d85 dee2b481 00000000 4404a6e8 00000017 0000400b 0000400b 0000400b 00000001 5cb69e8f 100647e4 00000180 100647ec 100647e4 00000000 0000001c 42c80000 00000001 a18513a0 381285fc 17faae3b 4c0a0d85 dee2b481 00000000 4404a6e8 100647e4 00000000 0000001c 42c80000 00000001 a18513a0 381285fc 17faae3b 4c0a0d85 dee2b481 00000000 4404a6e8 00000000 c6980054 00000000 a68869d3 a68869ee
00000004 00000020 00000001 99eba63a e341f093 32aa4870 0000053e 100647e4 08eb8567 ed689c38 42c80000 00000001 36a2b97b 603b5bf5 04e9ddb7 247b40e5 5d68dbc6 00000000 4404a6e8 00f227ee 00000000 00000000 35dc30e9 ef3c93ea 47c17926 3d157d5d c4f7775a 3df86810 93e16c27 4eed9328 dc8c6151 8df1d587 a91dd470 6948dc36 d633a3ff 050d5cb7 552a2522 02a35808 c7c34fb3 838077c0 6f39e8fb 8408a6ca cde415ad 4f9ad447 3d149857 00000000 3870e403 d4ad840e 6ba9660c 685dcb01 a75c8511 0a59dc43 e6eb6623 eb69a2ec 4d679327 dfb2b025 8ad3adb2 cab3aaa4 00000000 99eba63b 100647e4 00000001 99eba63a 100647e4 00000000 e341f099 42c80000 00000001 36a2b97b 603b5bf5 04e9ddb7 247b40e5 5d68dbc6 00000000 4404a6e8 100647e4 00000000 32aa4878 42c80000 00000001 36a2b97b 603b5bf5 04e9ddb7 247b40e5 5d68dbc6 00000000 4404a6e8 00000017 0000053e 0000053e 0000053e 00000000 d4ad840e 100647e4 00000180 100647e0 100647e4 00000000 00000010 42c80000 00000001 36a2b97b 603b5bf5 04e9ddb7 247b40e5 5d68dbc6 00000000 4404a6e8 100647e4 00000000 00000010 42c80000 00000001 36a2b97b 603b5bf5 04e9ddb7 247b40e5 5d68dbc6 00000000 4404a6e8 dfb2b026 8ad300ad babababa cab3aaa4 cab3aabf
00000005 80000008 00000001 9e07818e 9c63fc5a 5e1d43f0 0000042e 100647e4 e355de8e 0e1b6b6c 42c80000 00000001 ec3cb551 2ce9aaba 6be682ec 20eabd35 b591f8be 00000000 4404a6e8 8889c330 00000001 00000000 3f1c8668 ff88e910 1fe9cb59 c67b0a0b f61f470f b6808d68 f8f19a7b 42ab112d 4f6a2391 6ffce309 7d3f6ccb cdc43940 76c1b801 24da8e48 a3ab891d 02a9ca8b 92b0d263 7d100a6a c65d3e50 6723df96 07ff72aa 1201034b c7733e78 00000000 a13b10ce f046dbd8 d721e869 84ae512b 27709375 bfdcf802 06d8eada de892c79 6683ce6d 76084988 73609670 ffffffff 00000001 9e07818e 100647e4 00000001 9e07818e 100647e4 00000000 9c63fc5c 42c80000 00000001 ec3cb551 2ce9aaba 6be682ec 20eabd35 b591f8be 00000000 4404a6e8 100647e4 00000000 5e1d43fc 42c80000 00000001 ec3cb551 2ce9aaba 6be682ec 20eabd35 b591f8be 00000000 4404a6e8 00000017 0000042e 0000042e 0000042e 00000000 f046dbd8 100647e4 00000180 100647e8 100647e4 00000000 00000018 42c80000 00000001 ec3cb551 2ce9aaba 6be682ec 20eabd35 b591f8be 00000000 4404a6e8 100647e4 00000000 00000018 42c80000 00000001 ec3cb551 2ce9aaba 6be682ec 20eabd35 b591f8be 00000000 4404a6e8 76084989 73600096 00000000 00000000 0000001b
00000006 ffffffff 00000001 cb94d6c9 00000000 1431e0f0 00004026 100647e4 8fc01258 e6a81718 42c80000 00000001 41b7163c 3673ce17 5a880ac2 b2822d90 ba8e6697 00000000 4404a6e8 2ad0890a 00000000 00000002 4573e0fd 489e67e5 3f3b6e4a eca6b133 91da28be 1e96876f 4bdf471a 4d0b3250 dca3a140 c12364b5 d41ee3b7 f9579055 966760c0 63cca121 66f64845 dbb47cf0 f69b2703 b7452b7c cc37f2eb 36a81b27 43163ce0 e5306d08 72180995 00000001 d2472366 38419dbd 25e33758 e958192a 42d388db 7dec5333 7b94199a b289ad5f e68009c4 ffffffff bb03ed5b d95dc44b 00000000 cb94d6c9 100647e4 00000001 cb94d6c8 100647e4 00000000 00000009 42c80000 00000001 41b7163c 3673ce17 5a880ac2 b2822d90 ba8e6697 00000000 4404a6e8 100647e4 00000000 1431e0f8 42c80000 00000001 41b7163c 3673ce17 5a880ac2 b2822d90 ba8e6697 00000000 4404a6e8 00000017 00004026 00004026 00004026 00000001 38419dbd 100647e4 00000180 100647e4 100647e4 00000000 00000014 42c80000 00000001 41b7163c 3673ce17 5a880ac2 b2822d90 ba8e6697 00000000 4404a6e8 100647e4 00000000 00000014 42c80000 00000001 41b7163c 3673ce17 5a880ac2 b2822d90 ba8e6697 00000000 4404a6e8 00000000 bb0300ed babababa d95dc44b d95dc466
00000007 00000000 00000000 28faae2e a95d13a7 5e779c48 0000403d 100647e4 a4206365 f986df05 42c80000 00000001 524aae1b 0c9bf193 09bc5dd4 73a35cb8 dfec3ad8 00000000 4404a6e8 8346ee7d 00000001 00000002 e3a1e5a1 14937542 0b407672 65e9bea9 9c3427f6 77cafc07 ac26b32b 6fed8c23 036aa5c7 af719d72 13343308 aa430c4b cdfe4ab8 5f1eae4c 2705dd83 5ccec687 805b1d2c 6ca7feaa 80effbb6 e3a019c5 b9973717 2db6201a d5192fcc 00000001 3c4aaa5a 3da5b732 2cb8d924 0cd000ec b8da60b8 0d3f436c a21b1319 727dfd1a dbf27638 0da5b345 60fb7dbf 6ea37fcb 00000001 28faae2e 100647e4 00000001 28faae2e 100647e4 00000000 a95d13a4 42c80000 00000001 524aae1b 0c9bf193 09bc5dd4 73a35cb8 dfec3ad8 00000000 4404a6e8 100647e4 00000000 5e779c44 42c80000 00000001 524aae1b 0c9bf193 09bc5dd4 73a35cb8 dfec3ad8 00000000 4404a6e8 100647e4 0000403d 0000403d 0000403d 00000001 3da5b732 100647e4 00000180 100647ec 100647e4 00000000 100647ec 42c80000 00000001 524aae1b 0c9bf193 09bc5dd4 73a35cb8 dfec3ad8 00000000 4404a6e8 100647e4 00000000 100647ec 42c80000 00000001 524aae1b 0c9bf193 09bc5dd4 73a35cb8 dfec3ad8 00000000 4404a6e8 0da5b346 60fb007d 00000000 6ea37fcc 6ea37fe7
00000008 00000001 00000001 750a8a24 36c66e74 737c66c0 00004537 100647e4 e18ecf23 5dc430d1 42c80000 00000001 c970c3e4 cac79e03 e633a6ec 30bb2be2 9c6c9919 00000000 4404a6e8 dbe06dff 00000000 00000000 9eeb955e 51b26114 05640d68 f5b0f25c 59842cc7 292b44ef 8715c3cb f27bc0db 6b42cbdb d1db057f 6e1fddf1 b6201796 b408be2f 953615f6 9077f216 87c36d67 0e676db1 47aa679c 8c3fc85a b77389c5 5476ae31 5a20ef0a fa50089e 00000000 2f5d81a8 fd23fdaa 2ee94105 0a9c16be 1dd7222b ac8c659b 8780c66b 5ebc339c 6a080b30 e3f9f822 f7d888f7 8c868517 00000000 750a8a24 100647e4 00000001 750a8a24 100647e4 00000000 36c66e70 42c80000 00000001 c970c3e4 cac79e03 e633a6ec 30bb2be2 9c6c9919 00000000 4404a6e8 100647e4 00000000 737c66c0 42c80000 00000001 c970c3e4 cac79e03 e633a6ec 30bb2be2 9c6c9919 00000000 4404a6e8 00000017 00004537 00004537 00004537 00000000 fd23fdaa 100647e4 00000180 100647e0 100647e4 00000000 00000010 42c80000 00000001 c970c3e4 cac79e03 e633a6ec 30bb2be2 9c6c9919 00000000 4404a6e8 100647e4 00000000 00000010 42c80000 00000001 c970c3e4 cac79e03 e633a6ec 30bb2be2 9c6c9919 00000000 4404a6e8 e3f9f823 f7d80088 babababa 8c868517 8c868532
00000009 00000011 00000001 fef4d69c 00000000 0df005d8 0000012e 100647e4 4d6fc40f 381b072a 42c80000 00000001 e2fca799 27aa7fb6 836e8225 d216fef1 b0e006e4 00000000 4404a6e8 b4236775 00000001 00000000 15b34ac3 640fc3a2 80ae5a4f 9368fd97 5ab66ea3 50efa8a6 031e567f ccd321d8 e37637a7 66d0c2d2 faffdabd 5041ba51 73238b7c 8fc86971 58a5fe5f abcea756 8cdfdcb3 2d2e0c0a 62d89f00 33b245d9 51f98134 f8daea68 93500766 00000000 9e630c42 eaa9cb5a 52fd75f9 a0a6fed5 163ff232 fcd72578 374ea9f3 811622dc b011943f ffffffff 04cfa4f6 86c9cd8a 00000001 fef4d69c 100647e4 00000001 fef4d69c 100647e4 00000000 0000000a 42c80000 00000001 e2fca799 27aa7fb6 836e8225 d216fef1 b0e006e4 00000000 4404a6e8 100647e4 00000000 0df005da 42c80000 00000001 e2fca799 27aa7fb6 836e8225 d216fef1 b0e006e4 00000000 4404a6e8 00000017 0000012e 0000012e 0000012e 00000000 eaa9cb5a 100647e4 00000180 100647e8 100647e4 00000000 0000001a 42c80000 00000001 e2fca799 27aa7fb6 836e8225 d216fef1 b0e006e4 00000000 4404a6e8 100647e4 00000000 0000001a 42c80000 00000001 e2fca799 27aa7fb6 836e8225 d216fef1 b0e006e4 00000000 4404a6e8 00000000 04cf00a4 00000000 86c9cd8b 86c9cda6
0000000a 00000030 00000001 eda670bf c09519b6 2e91b380 0000401d 100647e4 01f9483a e1a48082 42c80000 00000001 f7aa68e5 f7adeb68 22d398b2 3174c4c7 1fdea95e 00000000 4404a6e8 42a68cfb 00000000 00000002 2365888d 9d1b3189 1a2fb685 d237a61e 71fa9f05 bc04d50e 6efbef7a 3f53bb16 c21024d6 fad20730 0c116919 82121bed cafea97a dd4b4199 e97f1f73 6427e4f0 8d11d428 ba665b2c 7f721e8e 17612de9 a66c3f43 10bf4024 bb47860f 00000001 2c42db7e df2ae1bd ef2b1fea a3368de2 27ae4b05 fed3806e 10dd4e5a c20a90e4 2f36d2c3 d4228c53 438ab06b ffffffff 00000000 eda670bf 100647e4 00000001 eda670be 100647e4 00000000 c09519b3 42c80000 00000001 f7aa68e5 f7adeb68 22d398b2 3174c4c7 1fdea95e 00000000 4404a6e8 100647e4 00000000 2e91b382 42c80000 00000001 f7aa68e5 f7adeb68 22d398b2 3174c4c7 1fdea95e 00000000 4404a6e8 00000017 0000401d 0000401d 0000401d 00000001 df2ae1bd 100647e4 00000180 100647e4 100647e4 00000000 00000016 42c80000 00000001 f7aa68e5 f7adeb68 22d398b2 3174c4c7 1fdea95e 00000000 4404a6e8 100647e4 00000000 00000016 42c80000 00000001 f7aa68e5 f7adeb68 22d398b2 3174c4c7 1fdea95e 00000000 4404a6e8 d4228c54 438a00b0 babababa ffffffff 0000001a
0000000b 000000fe 00000001 03a00d55 8d76d5cb 850da998 00004036 100647e4 95d40f45 3f3a665f 42c80000 00000001 a6ac7159 387bf386 95eb8d90 617a4bac 518c469f 00000000 4404a6e8 9b562d43 00000001 00000002 a1ab25b7 1ccf71ae f12c2166 673a7bb0 b646f06a 8d4e05a6 46f32ff1 df3c62eb 4e224c50 16f76fbd 5e79f380 e6373168 31eab79f 7805ea75 57a0e375 ec7b0378 e79f47d3 c7125f63 46b35937 d5054abb 9cb99835 0e8fad7d 5c265f8d 00000001 4a4477b2 2b808bc9 426b1628 df96df21 fa9fd320 9e7af696 31930eb4 44467b9e 65edcb44 21324fc6 621420d0 3c69cabb 00000001 03a00d55 100647e4 00000001 03a00d54 100647e4 00000000 8d76d5cf 42c80000 00000001 a6ac7159 387bf386 95eb8d90 617a4bac 518c469f 00000000 4404a6e8 100647e4 00000000 850da99e 42c80000 00000001 a6ac7159 387bf386 95eb8d90 617a4bac 518c469f 00000000 4404a6e8 00000017 00004036 00004036 00004036 00000001 2b808bc9 100647e4 00000180 100647ec 100647e4 00000000 0000001e 42c80000 00000001 a6ac7159 387bf386 95eb8d90 617a4bac 518c469f 00000000 4404a6e8 100647e4 00000000 0000001e 42c80000 00000001 a6ac7159 387bf386 95eb8d90 617a4bac 518c469f 00000000 4404a6e8 21324fc7 62140020 00000000 3c69cabc 3c69cad7
"#;

const SHADE: u32 = 0x33000000;
const SHADER_BASE: u32 = 0x33002000;
const SHADER: u32 = SHADER_BASE + 4;

fn fixture(ngi: &mut Ngi, row: &[u32], live: bool) {
    let mut shade = vec![0xbabababa; 0x1950 / 4];
    shade[0] = 0x10065108;
    shade[0xbd0 / 4] = SHADER;
    shade[0xbd4 / 4] = row[55];
    shade[0x1670 / 4] = row[56];
    shade[0x15f8 / 4] = row[58];
    shade[0x15fc / 4] = 0;
    shade[0xd38 / 4] = if live { row[127] } else { 0xbabababa };
    for i in 0..28 {
        shade[(0xd40 + i * 0x4c) / 4] = if live {
            row[128 + i]
        } else {
            row[57].wrapping_add(i as u32)
        };
    }
    let mut shader = vec![0xabababab; 46];
    shader[0] = 0x100652a4;
    shader[1] = 0x1006527c;
    shader[0x38 / 4..0x38 / 4 + 12].copy_from_slice(&row[7..19]);
    ngi.heap.blocks.insert(SHADE, shade);
    ngi.heap.blocks.insert(SHADER_BASE, shader);
    let owner = &mut ngi.terrain_view.main.owner;
    owner[0] = 0x100665b4;
    owner[0x160 / 4] = if row[2] != 0 { 0x10060de0 } else { 0 };
    owner[0x164 / 4] = row[1];
    owner[0x188 / 4] = SHADE;
    owner[0x190 / 4] = SHADER;
    ngi.terrain_view.stack = X87Stack::EMPTY;
    ngi.terrain_view.stack.status = row[6] as u16;
    ngi.terrain_buffers
        .settings_72c34
        .copy_from_slice(&row[19..55]);
}

fn check_row(ngi: &mut Ngi, row: &[u32], live: bool) {
    let id = row[0];
    fixture(ngi, row, live);
    let owner = ngi.terrain_view.main.owner;
    let component = ngi.terrain_view.main.component;
    let mut expected_heap = ngi.heap.blocks.clone();
    let mut desc = std::array::from_fn(|i| 0xa5a50000 + i as u32);
    let mut temp = std::array::from_fn(|i| 0x5a5a0000 + i as u32);
    desc[2] = row[3];
    temp[2] = row[4];
    let mut expected_desc = desc;
    expected_desc[..3].copy_from_slice(&[0x100647e4, 1, row[59]]);
    ngi.camera_shader_4f4b7(&mut desc, &mut temp);
    assert_eq!(desc, expected_desc, "{id:x}: first desc");
    assert_eq!(temp, row[63..75], "{id:x}: first temp");
    expected_heap.get_mut(&SHADER_BASE).unwrap()[0x38 / 4..0x38 / 4 + 12]
        .copy_from_slice(&row[63..75]);
    assert_eq!(ngi.heap.blocks, expected_heap, "{id:x}: first heap");
    assert_eq!(
        (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
        (row[88] as u16, 0xffff),
        "{id:x}: first x87"
    );

    // The layer walk writes only the carrier word in the reused temp area.
    temp[2] = row[5];
    if live {
        ngi.terrain_view.stack.status = row[125] as u16;
    }
    expected_desc[..3].copy_from_slice(&row[60..63]);
    ngi.camera_shader_4f54d(&mut desc, &mut temp);
    assert_eq!(desc, expected_desc, "{id:x}: second desc");
    assert_eq!(temp, row[75..87], "{id:x}: second temp");
    expected_heap.get_mut(&SHADER_BASE).unwrap()[0x38 / 4..0x38 / 4 + 12]
        .copy_from_slice(&row[75..87]);
    assert_eq!(ngi.heap.blocks, expected_heap, "{id:x}: second heap");
    assert_eq!(
        (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
        (row[89] as u16, 0xffff),
        "{id:x}: second x87"
    );

    // The native callback boundary provides the stack word, or leaves it
    // from 2f490 when the callback pointer is null.
    if row[2] != 0 {
        temp[0] = row[87];
    } else {
        assert_eq!(temp[0], row[87], "{id:x}: no-callback stack word");
    }
    if live {
        ngi.terrain_view.stack.status = row[126] as u16;
    }
    expected_desc.copy_within(0..10, 2);
    expected_desc[..3].copy_from_slice(&row[93..96]);
    let registers = ngi.finish_camera_frame_13ce1(SHADE, &mut desc, &mut temp);
    assert_eq!(registers, (row[91], row[92]), "{id:x}: finish EAX/EDX");
    assert_eq!(desc, expected_desc, "{id:x}: finish desc");
    assert_eq!(temp, row[96..108], "{id:x}: finish temp");
    assert_eq!(
        (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
        (row[90] as u16, 0xffff),
        "{id:x}: finish x87"
    );
    expected_heap.get_mut(&SHADER_BASE).unwrap()[0x38 / 4..0x38 / 4 + 12]
        .copy_from_slice(&row[108..120]);
    let expected_shade = expected_heap.get_mut(&SHADE).unwrap();
    for (offset, value) in [0xbd4, 0x1670, 0xd38].into_iter().zip(&row[120..123]) {
        expected_shade[offset / 4] = *value;
    }
    for i in 0..28 {
        let index = (0xd40 + i * 0x4c) / 4;
        expected_shade[index] = expected_shade[index].wrapping_add(u32::from(row[58] != 0));
    }
    assert_eq!(expected_shade[0xd40 / 4], row[123], "{id:x}: first age");
    assert_eq!(expected_shade[0x1544 / 4], row[124], "{id:x}: last age");
    for (offset, index) in [
        (0xcc0, 4),
        (0xcc4, 3),
        (0xcc8, 25),
        (0x15f8, 9),
        (0x15fc, 15),
        (0x1644, 8),
        (0x1648, 7),
        (0x1650, 11),
        (0x1654, 10),
        (0x164c, 14),
        (0x1658, 17),
        (0x165c, 16),
        (0x1660, 27),
        (0x1664, 28),
        (0x1668, 26),
        (0x166c, 30),
    ] {
        expected_shade[offset / 4] = row[19 + index];
    }
    assert_eq!(ngi.heap.blocks, expected_heap, "{id:x}: finish heap");
    assert_eq!(ngi.terrain_view.main.owner, owner, "{id:x}: owner");
    assert_eq!(
        ngi.terrain_view.main.component, component,
        "{id:x}: component"
    );
    assert_eq!(
        ngi.terrain_buffers.settings_72c34,
        row[19..55],
        "{id:x}: settings"
    );
}

fn check_vectors(text: &str, live: bool, count: usize) {
    let (_, mut ngi) = started_textures();
    let mut seen = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let row: Vec<_> = line
            .split_ascii_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(row.len(), if live { 156 } else { 125 });
        check_row(&mut ngi, &row, live);
        seen += 1;
    }
    assert_eq!(seen, count);
    println!("matched {seen} camera frames, {} shader calls", seen * 3);
}

#[test]
fn camera_shader_matches_original_small() {
    check_vectors(SMALL, false, 12);
}

#[test]
#[ignore]
fn camera_shader_matches_original_full() {
    let path = std::env::var_os("FPARKAN_TERRAIN_CAMERA_SHADER").unwrap();
    check_vectors(&std::fs::read_to_string(path).unwrap(), false, 4096);
}

#[test]
#[ignore]
fn camera_shader_matches_original_live() {
    let path = std::env::var_os("FPARKAN_TERRAIN_CAMERA_LIVE").unwrap();
    check_vectors(&std::fs::read_to_string(path).unwrap(), true, 96);
}

#[test]
fn camera_shader_rejects_unknown_interface() {
    let (_, mut ngi) = started_textures();
    let row: Vec<_> = SMALL
        .split_ascii_whitespace()
        .take(125)
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect();
    for (call, rva) in [
        (
            Ngi::camera_shader_4f4b7 as fn(&mut Ngi, &mut [u32; 12], &mut [u32; 12]),
            "0x4f4f4",
        ),
        (Ngi::camera_shader_4f54d, "0x4f566"),
    ] {
        for address in [0, 0x44556678, SHADER_BASE] {
            fixture(&mut ngi, &row, false);
            ngi.terrain_view.main.owner[0x190 / 4] = address;
            let initial_heap = ngi.heap.blocks.clone();
            let stack = ngi.terrain_view.stack;
            let mut desc = [0xa5a5a5a5; 12];
            let mut temp = [0x5a5a5a5a; 12];
            let panic = catch_unwind(AssertUnwindSafe(|| call(&mut ngi, &mut desc, &mut temp)))
                .expect_err("missing shader vtable error");
            let message = panic.downcast_ref::<String>().unwrap();
            assert!(message.contains(rva), "{message}");
            assert_eq!(ngi.heap.blocks, initial_heap);
            assert_eq!(ngi.terrain_view.stack, stack);
            assert_eq!(temp, [0x5a5a5a5a; 12]);
        }
    }
}
