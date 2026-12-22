// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::{Release, ReleaseFile};
use anyhow::{Context, Result};

// Measured inside the official v0.5.26, v0.5.23, v0.5.20 and v0.5.19 Windows ZIPs after validating
// SHA256SUMS.txt. The optional W4A4 DLL is a separate upstream release asset.
// All of them ship identical CUDA dependencies. 0.5.24+ also brings three LGPL FFmpeg DLLs of its own.
const CUBLAS_128: ReleaseFile = ReleaseFile::new(
    "cublasLt64_12.dll",
    674_667_520,
    "b199d1ff892a81b7fd3d57ba1781549609b41500b36008fef326038393ad46c7",
);
const CUDART_128: ReleaseFile = ReleaseFile::new(
    "cudart64_12.dll",
    573_952,
    "c2c9a9c22a9bcba90e261825968836787b331038047a26770cffb7a583c28344",
);
const CUBLAS_134: ReleaseFile = ReleaseFile::new(
    "cublasLt64_13.dll",
    493_474_416,
    "cad63434448e7141629e240ea093ad596a7ef6a0f67b468ba9bc1df6e1eeee33",
);
const CUDART_134: ReleaseFile = ReleaseFile::new(
    "cudart64_13.dll",
    551_024,
    "d26fd1c2629594759af569a5252f94e4568d4ebeca67dc323834deb141aa278a",
);

const AVCODEC: ReleaseFile = ReleaseFile::new(
    "avcodec-59.dll",
    1_576_448,
    "a4f56b8b28e8d4a00bb27d018382fc23f67bb6d7af77b7ecfa8c0bfed98048d1",
);
const AVFORMAT: ReleaseFile = ReleaseFile::new(
    "avformat-59.dll",
    490_496,
    "7d1ccd5a13862349502156d3321b582bb217e677515d590a9fd17eb57c491eb1",
);
const AVUTIL: ReleaseFile = ReleaseFile::new(
    "avutil-57.dll",
    897_024,
    "f76f7877b1ac4d6579fb5b60e70f852161ddc022b7fbc81d93899b53c7a2f990",
);

const WINDOWS: &[Release] = &[
    Release {
        version: "0.5.26",
        executable: ReleaseFile::new(
            "tela.exe",
            167_302_656,
            "2bef6f467e524a41165671785ff63e5d9d54ddcf335007d88b896a7ccc840e1d",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                165_901_312,
                "f8c1a420f1d8767b90078920771211168d78e84b690a414ff2d2f1adc2578ec9",
            ),
            CUBLAS_128,
            CUDART_128,
            AVCODEC,
            AVFORMAT,
            AVUTIL,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            46_647_808,
            "f3650a88d61ff4187eaf1865c52fac9554da54494381cddf6fb760a3a3cf55cd",
        ),
    },
    Release {
        version: "0.5.26",
        executable: ReleaseFile::new(
            "tela.exe",
            140_701_184,
            "f069a6d901b9a049f2992c91e370f700a752d8d1d6415202bc10f82fe3e3eee8",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                139_299_840,
                "38f70d6ae9c58e63f4592fac743446f57c3ad61a4bbe4be05e410f278cb0da9c",
            ),
            CUBLAS_134,
            CUDART_134,
            AVCODEC,
            AVFORMAT,
            AVUTIL,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            37_351_424,
            "caa9f1aee7711ca3ae2a589e44447f42c3cfe75cd2e90c4f24ac8c5f10c8741b",
        ),
    },
    Release {
        version: "0.5.23",
        executable: ReleaseFile::new(
            "tela.exe",
            160_956_416,
            "3b48cecf2e8606399f0793749b5072266e466c906e4cafbee168caf2646dc39d",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                159_756_800,
                "de2eeacfa82e3600ac8d749524bf4620339e656ae69cb1c333cfbd1f3822c6f5",
            ),
            CUBLAS_128,
            CUDART_128,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            46_635_520,
            "f4093b6aa353e83aa0fc866e3635be1cebf28984f2f48e2729e8d31ad8eb65dd",
        ),
    },
    Release {
        version: "0.5.23",
        executable: ReleaseFile::new(
            "tela.exe",
            135_188_480,
            "de655646f8d664f0b0ccfdbffcadc7fa3e480c412a0893065a11b4cd2dc87702",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                133_988_864,
                "6a1861f2f01ef0b13649e1af1b8644ad59ba30ea89ae38b656679903bcb12643",
            ),
            CUBLAS_134,
            CUDART_134,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            37_342_208,
            "8a1cbbcc926812e293be30fa73c48b7da5bb4342e839c27cf9cb911048f92ee9",
        ),
    },
    Release {
        version: "0.5.20",
        executable: ReleaseFile::new(
            "tela.exe",
            155_094_528,
            "a0aff1f350cca578cc16528fc7aa4e4aa38f8986ba026101eb9f4760abf4c183",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                154_008_576,
                "9f8bc1ec95e819cf5ee5e6e27d1cd0843aac2325960d6cc099486ee13f651fce",
            ),
            CUBLAS_128,
            CUDART_128,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            46_221_824,
            "cac54b36b46beeeb3dad0ce7986d6125951481e8486ed8f037b871e1af90f7f0",
        ),
    },
    Release {
        version: "0.5.20",
        executable: ReleaseFile::new(
            "tela.exe",
            129_857_536,
            "d136cde5119a85a99af5a5fc0229286df5322e32a5748b4863a2bd36dccdcff2",
        ),
        required: &[
            ReleaseFile::new(
                "tela.dll",
                128_769_536,
                "90b95c0708b3b162259ac8fea0cbaa8f848fbc66f4ac2c984b21709805d21dd8",
            ),
            CUBLAS_134,
            CUDART_134,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            37_001_728,
            "6f10f8a44f014e85caf9673e54d7d9708c7b5f94ab5f999df11747cde3bf981f",
        ),
    },
    Release {
        version: "0.5.19",
        executable: ReleaseFile::new(
            "tela.exe",
            156_716_032,
            "6e06999a1ccecb6f6960ad8ede66b9261f06da21d2baf8893848e6c993fd0176",
        ),
        required: &[
            ReleaseFile::new(
                "h3.dll",
                155_670_016,
                "f77d8a4058fd01e1ba015819b7f584b27f139d65f820055321c2cb3a9c2598f2",
            ),
            ReleaseFile::new(
                "tela.dll",
                155_670_016,
                "f77d8a4058fd01e1ba015819b7f584b27f139d65f820055321c2cb3a9c2598f2",
            ),
            CUBLAS_128,
            CUDART_128,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            39_699_968,
            "3a245a095efaa5733a58c26526c231431d95f50a50aecb7732b984aff3abfae7",
        ),
    },
    Release {
        version: "0.5.19",
        executable: ReleaseFile::new(
            "tela.exe",
            131_476_992,
            "eb341e8cd9a7538fee5e68a6057a95a288e10d41f00a418e8c7a64e06799a63d",
        ),
        required: &[
            ReleaseFile::new(
                "h3.dll",
                130_429_440,
                "367c1eaf5ac8776f24e6446ced4ffd65a4d09c1feaf73d627193dc886b56761d",
            ),
            ReleaseFile::new(
                "tela.dll",
                130_429_440,
                "367c1eaf5ac8776f24e6446ced4ffd65a4d09c1feaf73d627193dc886b56761d",
            ),
            CUBLAS_134,
            CUDART_134,
        ],
        optional: ReleaseFile::new(
            "tela_w4a4.dll",
            31_741_952,
            "9307a4343cd5376768e9c9bb96344dcd0c645a86a0a2766df3411f76a945af14",
        ),
    },
];

// Size selects a candidate only. The verifier checks every SHA-256 before returning its version.
pub(super) fn for_executable(bytes: u64) -> Result<&'static Release> {
    WINDOWS
        .iter()
        .find(|release| release.executable.bytes == bytes)
        .context("Unknown Tela executable")
}
