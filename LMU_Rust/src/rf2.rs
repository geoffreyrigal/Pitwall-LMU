//! Accès à la mémoire partagée du plugin rF2 (rFactor2SharedMemoryMapPlugin64),
//! utilisée par LMU.
//!
//! Traduction de `pyRfactor2SharedMemory/rF2data.py` (structures) et
//! `pyRfactor2SharedMemory/sharedMemoryAPI.py` (fonctions d'accès).
//! Les noms des champs sont gardés identiques au C/Python pour pouvoir
//! comparer facilement les deux versions.
//!
//! Différence avec Python : ctypes lit la mémoire « en direct », sans
//! protection contre une écriture du jeu en cours. Ici, chaque lecture
//! copie le buffer et vérifie `mVersionUpdateBegin == mVersionUpdateEnd`,
//! ce qui garantit une copie cohérente.
#![allow(non_snake_case, non_camel_case_types)]

use std::mem::size_of;

pub const MAX_MAPPED_VEHICLES: usize = 128;
pub const MAX_MAPPED_IDS: usize = 512;
pub const MAX_RULES_INSTRUCTION_MSG_LEN: usize = 96;
pub const MAX_STATUS_MSG_LEN: usize = 128;

pub const MM_TELEMETRY_FILE_NAME: &str = "$rFactor2SMMP_Telemetry$";
pub const MM_SCORING_FILE_NAME: &str = "$rFactor2SMMP_Scoring$";
pub const MM_EXTENDED_FILE_NAME: &str = "$rFactor2SMMP_Extended$";

// ───────────────────────────── Structures ─────────────────────────────
// c_int → i32, c_short → i16, c_ubyte → u8, c_float → f32, c_double → f64
// `_pack_ = 4` → `#[repr(C, packed(4))]`

#[repr(C, packed(4))]
#[derive(Clone, Copy, Debug, Default)]
pub struct rF2Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2Wheel {
    pub mSuspensionDeflection: f64,
    pub mRideHeight: f64,
    pub mSuspForce: f64,
    pub mBrakeTemp: f64,
    pub mBrakePressure: f64,
    pub mRotation: f64,
    pub mLateralPatchVel: f64,
    pub mLongitudinalPatchVel: f64,
    pub mLateralGroundVel: f64,
    pub mLongitudinalGroundVel: f64,
    pub mCamber: f64,
    pub mLateralForce: f64,
    pub mLongitudinalForce: f64,
    pub mTireLoad: f64,
    pub mGripFract: f64,
    pub mPressure: f64,
    pub mTemperature: [f64; 3],
    pub mWear: f64,
    pub mTerrainName: [u8; 16],
    pub mSurfaceType: u8,
    pub mFlat: u8,
    pub mDetached: u8,
    pub mStaticUndeflectedRadius: u8,
    pub mVerticalTireDeflection: f64,
    pub mWheelYLocation: f64,
    pub mToe: f64,
    pub mTireCarcassTemperature: f64,
    pub mTireInnerLayerTemperature: [f64; 3],
    pub mExpansion: [u8; 24],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2VehicleTelemetry {
    pub mID: i32,
    pub mDeltaTime: f64,
    pub mElapsedTime: f64,
    pub mLapNumber: i32,
    pub mLapStartET: f64,
    pub mVehicleName: [u8; 64],
    pub mTrackName: [u8; 64],
    pub mPos: rF2Vec3,
    pub mLocalVel: rF2Vec3,
    pub mLocalAccel: rF2Vec3,
    pub mOri: [rF2Vec3; 3],
    pub mLocalRot: rF2Vec3,
    pub mLocalRotAccel: rF2Vec3,
    pub mGear: i32,
    pub mEngineRPM: f64,
    pub mEngineWaterTemp: f64,
    pub mEngineOilTemp: f64,
    pub mClutchRPM: f64,
    pub mUnfilteredThrottle: f64,
    pub mUnfilteredBrake: f64,
    pub mUnfilteredSteering: f64,
    pub mUnfilteredClutch: f64,
    pub mFilteredThrottle: f64,
    pub mFilteredBrake: f64,
    pub mFilteredSteering: f64,
    pub mFilteredClutch: f64,
    pub mSteeringShaftTorque: f64,
    pub mFront3rdDeflection: f64,
    pub mRear3rdDeflection: f64,
    pub mFrontWingHeight: f64,
    pub mFrontRideHeight: f64,
    pub mRearRideHeight: f64,
    pub mDrag: f64,
    pub mFrontDownforce: f64,
    pub mRearDownforce: f64,
    pub mFuel: f64,
    pub mEngineMaxRPM: f64,
    pub mScheduledStops: u8,
    pub mOverheating: u8,
    pub mDetached: u8,
    pub mHeadlights: u8,
    pub mDentSeverity: [u8; 8],
    pub mLastImpactET: f64,
    pub mLastImpactMagnitude: f64,
    pub mLastImpactPos: rF2Vec3,
    pub mEngineTorque: f64,
    pub mCurrentSector: i32,
    pub mSpeedLimiter: u8,
    pub mMaxGears: u8,
    pub mFrontTireCompoundIndex: u8,
    pub mRearTireCompoundIndex: u8,
    pub mFuelCapacity: f64,
    pub mFrontFlapActivated: u8,
    pub mRearFlapActivated: u8,
    pub mRearFlapLegalStatus: u8,
    pub mIgnitionStarter: u8,
    pub mFrontTireCompoundName: [u8; 18],
    pub mRearTireCompoundName: [u8; 18],
    pub mSpeedLimiterAvailable: u8,
    pub mAntiStallActivated: u8,
    pub mUnused: [u8; 2],
    pub mVisualSteeringWheelRange: f32,
    pub mRearBrakeBias: f64,
    pub mTurboBoostPressure: f64,
    pub mPhysicsToGraphicsOffset: [f32; 3],
    pub mPhysicalSteeringWheelRange: f32,
    pub mExpansion: [u8; 152],
    pub mWheels: [rF2Wheel; 4],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2ScoringInfo {
    pub mTrackName: [u8; 64],
    pub mSession: i32,
    pub mCurrentET: f64,
    pub mEndET: f64,
    pub mMaxLaps: i32,
    pub mLapDist: f64,
    pub pointer1: [u8; 8],
    pub mNumVehicles: i32,
    pub mGamePhase: u8,
    pub mYellowFlagState: u8,
    pub mSectorFlag: [u8; 3],
    pub mStartLight: u8,
    pub mNumRedLights: u8,
    pub mInRealtime: u8,
    pub mPlayerName: [u8; 32],
    pub mPlrFileName: [u8; 64],
    pub mDarkCloud: f64,
    pub mRaining: f64,
    pub mAmbientTemp: f64,
    pub mTrackTemp: f64,
    pub mWind: rF2Vec3,
    pub mMinPathWetness: f64,
    pub mMaxPathWetness: f64,
    pub mGameMode: u8,
    pub mIsPasswordProtected: u8,
    pub mServerPort: i16,
    pub mServerPublicIP: i32,
    pub mMaxPlayers: i32,
    pub mServerName: [u8; 32],
    pub mStartET: f32,
    pub mAvgPathWetness: f64,
    pub mExpansion: [u8; 200],
    pub pointer2: [u8; 8],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2VehicleScoring {
    pub mID: i32,
    pub mDriverName: [u8; 32],
    pub mVehicleName: [u8; 64],
    pub mTotalLaps: i16,
    pub mSector: u8,
    pub mFinishStatus: u8,
    pub mLapDist: f64,
    pub mPathLateral: f64,
    pub mTrackEdge: f64,
    pub mBestSector1: f64,
    pub mBestSector2: f64,
    pub mBestLapTime: f64,
    pub mLastSector1: f64,
    pub mLastSector2: f64,
    pub mLastLapTime: f64,
    pub mCurSector1: f64,
    pub mCurSector2: f64,
    pub mNumPitstops: i16,
    pub mNumPenalties: i16,
    pub mIsPlayer: u8,
    pub mControl: u8,
    pub mInPits: u8,
    pub mPlace: u8,
    pub mVehicleClass: [u8; 32],
    pub mTimeBehindNext: f64,
    pub mLapsBehindNext: i32,
    pub mTimeBehindLeader: f64,
    pub mLapsBehindLeader: i32,
    pub mLapStartET: f64,
    pub mPos: rF2Vec3,
    pub mLocalVel: rF2Vec3,
    pub mLocalAccel: rF2Vec3,
    pub mOri: [rF2Vec3; 3],
    pub mLocalRot: rF2Vec3,
    pub mLocalRotAccel: rF2Vec3,
    pub mHeadlights: u8,
    pub mPitState: u8,
    pub mServerScored: u8,
    pub mIndividualPhase: u8,
    pub mQualification: i32,
    pub mTimeIntoLap: f64,
    pub mEstimatedLapTime: f64,
    pub mPitGroup: [u8; 24],
    pub mFlag: u8,
    pub mUnderYellow: u8,
    pub mCountLapFlag: u8,
    pub mInGarageStall: u8,
    pub mUpgradePack: [u8; 16],
    pub mPitLapDist: f32,
    pub mBestLapSector1: f32,
    pub mBestLapSector2: f32,
    pub mExpansion: [u8; 48],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2PhysicsOptions {
    pub mTractionControl: u8,
    pub mAntiLockBrakes: u8,
    pub mStabilityControl: u8,
    pub mAutoShift: u8,
    pub mAutoClutch: u8,
    pub mInvulnerable: u8,
    pub mOppositeLock: u8,
    pub mSteeringHelp: u8,
    pub mBrakingHelp: u8,
    pub mSpinRecovery: u8,
    pub mAutoPit: u8,
    pub mAutoLift: u8,
    pub mAutoBlip: u8,
    pub mFuelMult: u8,
    pub mTireMult: u8,
    pub mMechFail: u8,
    pub mAllowPitcrewPush: u8,
    pub mRepeatShifts: u8,
    pub mHoldClutch: u8,
    pub mAutoReverse: u8,
    pub mAlternateNeutral: u8,
    pub mAIControl: u8,
    pub mUnused1: u8,
    pub mUnused2: u8,
    pub mManualShiftOverrideTime: f32,
    pub mAutoShiftOverrideTime: f32,
    pub mSpeedSensitiveSteering: f32,
    pub mSteerRatioSpeed: f32,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2TrackedDamage {
    pub mMaxImpactMagnitude: f64,
    pub mAccumulatedImpactMagnitude: f64,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2VehScoringCapture {
    pub mID: i32,
    pub mPlace: u8,
    pub mIsPlayer: u8,
    pub mFinishStatus: u8,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2SessionTransitionCapture {
    pub mGamePhase: u8,
    pub mSession: i32,
    pub mNumScoringVehicles: i32,
    pub mScoringVehicles: [rF2VehScoringCapture; MAX_MAPPED_VEHICLES],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2Telemetry {
    pub mVersionUpdateBegin: i32,
    pub mVersionUpdateEnd: i32,
    pub mBytesUpdatedHint: i32,
    pub mNumVehicles: i32,
    pub mVehicles: [rF2VehicleTelemetry; MAX_MAPPED_VEHICLES],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2Scoring {
    pub mVersionUpdateBegin: i32,
    pub mVersionUpdateEnd: i32,
    pub mBytesUpdatedHint: i32,
    pub mScoringInfo: rF2ScoringInfo,
    pub mVehicles: [rF2VehicleScoring; MAX_MAPPED_VEHICLES],
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct rF2Extended {
    pub mVersionUpdateBegin: i32,
    pub mVersionUpdateEnd: i32,
    pub mVersion: [u8; 12],
    pub is64bit: u8,
    pub mPhysics: rF2PhysicsOptions,
    pub mTrackedDamages: [rF2TrackedDamage; MAX_MAPPED_IDS],
    pub mInRealtimeFC: u8,
    pub mMultimediaThreadStarted: u8,
    pub mSimulationThreadStarted: u8,
    pub mSessionStarted: u8,
    pub mTicksSessionStarted: f64,
    pub mTicksSessionEnded: f64,
    pub mSessionTransitionCapture: rF2SessionTransitionCapture,
    pub mDisplayedMessageUpdateCapture: [u8; 128],
    pub mDirectMemoryAccessEnabled: u8,
    pub mTicksStatusMessageUpdated: f64,
    pub mStatusMessage: [u8; MAX_STATUS_MSG_LEN],
    pub mTicksLastHistoryMessageUpdated: f64,
    pub mLastHistoryMessage: [u8; MAX_STATUS_MSG_LEN],
    pub mCurrentPitSpeedLimit: f32,
    pub mSCRPluginEnabled: u8,
    pub mSCRPluginDoubleFileType: i32,
    pub mTicksLSIPhaseMessageUpdated: f64,
    pub mLSIPhaseMessage: [u8; MAX_RULES_INSTRUCTION_MSG_LEN],
    pub mTicksLSIPitStateMessageUpdated: f64,
    pub mLSIPitStateMessage: [u8; MAX_RULES_INSTRUCTION_MSG_LEN],
    pub mTicksLSIOrderInstructionMessageUpdated: f64,
    pub mLSIOrderInstructionMessage: [u8; MAX_RULES_INSTRUCTION_MSG_LEN],
    pub mTicksLSIRulesInstructionMessageUpdated: f64,
    pub mLSIRulesInstructionMessage: [u8; MAX_RULES_INSTRUCTION_MSG_LEN],
    pub mUnsubscribedBuffersMask: i32,
    pub mHWControlInputEnabled: u8,
    pub mWeatherControlInputEnabled: u8,
    pub mRulesControlInputEnabled: u8,
}

/// Marque les buffers lisibles depuis la mémoire partagée.
///
/// # Safety
/// Le type doit être `repr(C)`, ne contenir que des entiers/flottants/tableaux
/// (toute suite d'octets est une valeur valide), et commencer par
/// `mVersionUpdateBegin: i32` puis `mVersionUpdateEnd: i32`.
pub unsafe trait MappedBuffer: Copy {
    const NAME: &'static str;
}
unsafe impl MappedBuffer for rF2Telemetry {
    const NAME: &'static str = MM_TELEMETRY_FILE_NAME;
}
unsafe impl MappedBuffer for rF2Scoring {
    const NAME: &'static str = MM_SCORING_FILE_NAME;
}
unsafe impl MappedBuffer for rF2Extended {
    const NAME: &'static str = MM_EXTENDED_FILE_NAME;
}

// ───────────────────────────── Chaînes C ─────────────────────────────

/// Équivalent de `Cbytestring2Python` : coupe au premier `\0`, décode en
/// UTF-8, sinon en Windows-1252, puis retire les espaces de fin.
pub fn cbytestring(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    let s = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| cp1252_char(b)).collect(),
    };
    s.trim_end().to_owned()
}

fn cp1252_char(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

// ───────────────────────────── Mémoire partagée ─────────────────────────────

/// Une vue sur un des buffers nommés du plugin.
struct Mapping {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    view: *const u8,
    size: usize,
}

// La vue est en lecture seule et n'est jamais lue que par copie.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl Mapping {
    /// Comme `mmap.mmap(0, size, name)` en Python : ouvre le buffer nommé,
    /// ou le crée (rempli de zéros) si le jeu ne l'a pas encore créé.
    #[cfg(windows)]
    fn open(name: &str, size: usize) -> std::io::Result<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READWRITE,
        };

        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let size64 = size as u64;
        unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                (size64 >> 32) as u32,
                size64 as u32,
                wide.as_ptr(),
            );
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size);
            if view.Value.is_null() {
                let err = std::io::Error::last_os_error();
                CloseHandle(handle);
                return Err(err);
            }
            Ok(Self { handle, view: view.Value as *const u8, size })
        }
    }

    #[cfg(not(windows))]
    fn open(name: &str, _size: usize) -> std::io::Result<Self> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!("{name} : la mémoire partagée rF2 n'existe que sous Windows"),
        ))
    }

    /// Copie le buffer en vérifiant qu'il n'était pas en cours d'écriture.
    fn read<T: MappedBuffer>(&self) -> Box<T> {
        const MAX_TRIES: usize = 10;
        assert_eq!(self.size, size_of::<T>());
        let mut out = Box::<T>::new_zeroed();
        let dst = out.as_mut_ptr().cast::<u8>();
        for _ in 0..MAX_TRIES {
            // SAFETY : la vue fait `size_of::<T>()` octets, `out` aussi.
            let (begin, end) = unsafe {
                std::ptr::copy_nonoverlapping(self.view, dst, size_of::<T>());
                (
                    dst.cast::<i32>().read_unaligned(),
                    dst.add(4).cast::<i32>().read_unaligned(),
                )
            };
            if begin == end {
                break;
            }
            std::hint::spin_loop();
        }
        // SAFETY : `MappedBuffer` garantit que tout contenu est valide.
        unsafe { out.assume_init() }
    }
}

#[cfg(windows)]
impl Drop for Mapping {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view as *mut _ });
            CloseHandle(self.handle);
        }
    }
}

/// Équivalent de `SimInfoAPI` : ouvre les buffers Telemetry, Scoring et Extended.
pub struct SimInfoAPI {
    tele: Mapping,
    scor: Mapping,
    ext: Mapping,
}

/// Version minimale du plugin acceptée (comme `minimumSupportedVersionParts`).
const MINIMUM_SUPPORTED_VERSION_PARTS: [u32; 4] = [3, 6, 0, 0];
const HELP: &str = "\nShared Memory is installed by Crew Chief or you can install it yourself.\n\
    Please update rFactor2SharedMemoryMapPlugin64.dll, see\n\
    https://forum.studio-397.com/index.php?threads/rf2-shared-memory-tools-for-developers.54282/";

impl SimInfoAPI {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            tele: Mapping::open(rF2Telemetry::NAME, size_of::<rF2Telemetry>())?,
            scor: Mapping::open(rF2Scoring::NAME, size_of::<rF2Scoring>())?,
            ext: Mapping::open(rF2Extended::NAME, size_of::<rF2Extended>())?,
        })
    }

    /// `info.Rf2Tele`
    pub fn Rf2Tele(&self) -> Box<rF2Telemetry> {
        self.tele.read()
    }

    /// `info.Rf2Scor`
    pub fn Rf2Scor(&self) -> Box<rF2Scoring> {
        self.scor.read()
    }

    /// `info.Rf2Ext`
    pub fn Rf2Ext(&self) -> Box<rF2Extended> {
        self.ext.read()
    }

    /// `versionCheck()` : renvoie le message et si la mémoire est utilisable.
    pub fn versionCheck(&self) -> (String, bool) {
        version_check(&self.Rf2Ext())
    }

    /// `isSharedMemoryAvailable()`
    pub fn isSharedMemoryAvailable(&self) -> bool {
        self.versionCheck().1
    }
}

/// Logique de `versionCheck()` sur un buffer Extended déjà lu.
pub fn version_check(ext: &rF2Extended) -> (String, bool) {
    let version_str = cbytestring(&ext.mVersion);
    if version_str.is_empty() {
        return (format!("\nrFactor 2 Shared Memory not present.{HELP}"), false);
    }
    let parts: Vec<&str> = version_str.split('.').collect();
    if parts.len() != 4 {
        return (
            format!("Corrupt or leaked rFactor 2 Shared Memory.  Version string: {version_str}{HELP}"),
            false,
        );
    }

    let (mut sm_ver, mut min_ver, mut factor) = (0u64, 0u64, 1u64);
    for i in (0..4).rev() {
        let Ok(part) = parts[i].parse::<u64>() else {
            return (
                format!(
                    "Corrupt or leaked rFactor 2 Shared Memory version.  Version string: {version_str}{HELP}"
                ),
                false,
            );
        };
        sm_ver += part * factor;
        min_ver += u64::from(MINIMUM_SUPPORTED_VERSION_PARTS[i]) * factor;
        factor *= 100;
    }

    if sm_ver < min_ver {
        let min = MINIMUM_SUPPORTED_VERSION_PARTS.map(|p| p.to_string()).join(".");
        return (
            format!(
                "Unsupported rFactor 2 Shared Memory version: {version_str}  Minimum supported version is: {min}{HELP}"
            ),
            false,
        );
    }

    let mut msg = format!("\nrFactor 2 Shared Memory\nversion: {version_str} 64bit.");
    if ext.mDirectMemoryAccessEnabled != 0 {
        if ext.mSCRPluginEnabled != 0 {
            let dft = ext.mSCRPluginDoubleFileType;
            msg += &format!("  Stock Car Rules plugin enabled. (DFT:{dft}");
        } else {
            msg += "  DMA enabled.";
        }
    }
    if ext.is64bit == 0 {
        msg += "\nOnly 64bit version of rFactor 2 is supported.";
        (msg, false)
    } else {
        (msg, true)
    }
}

/// `__playersDriverNum()` : index du joueur dans `Rf2Scor.mVehicles`.
/// Python ne regarde que les 50 premières voitures et renvoie 49 si le
/// joueur n'est pas trouvé ; ici on parcourt toutes les voitures et on
/// renvoie `None`.
pub fn players_driver_num(scor: &rF2Scoring) -> Option<usize> {
    scor.mVehicles.iter().position(|v| v.mIsPlayer != 0)
}

/// Index de la télémétrie du joueur dans `Rf2Tele.mVehicles`.
/// Python réutilise l'index du Scoring, mais l'ordre des deux tableaux
/// n'est pas garanti identique : on cherche donc la voiture par `mID`,
/// avec l'index du Scoring en secours.
pub fn players_telemetry_num(scor: &rF2Scoring, tele: &rF2Telemetry) -> Option<usize> {
    let idx = players_driver_num(scor)?;
    let id = scor.mVehicles[idx].mID;
    let n = usize::try_from(tele.mNumVehicles).unwrap_or(0).min(MAX_MAPPED_VEHICLES);
    tele.mVehicles[..n].iter().position(|v| v.mID == id).or(Some(idx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    /// Tailles et positions relevées avec `ctypes.sizeof` / `.offset`
    /// sur `pyRfactor2SharedMemory/rF2data.py`.
    #[test]
    fn layout_identique_a_python() {
        assert_eq!(size_of::<rF2Vec3>(), 24);
        assert_eq!(size_of::<rF2Wheel>(), 260);
        assert_eq!(size_of::<rF2VehicleTelemetry>(), 1888);
        assert_eq!(size_of::<rF2ScoringInfo>(), 548);
        assert_eq!(size_of::<rF2VehicleScoring>(), 584);
        assert_eq!(size_of::<rF2PhysicsOptions>(), 40);
        assert_eq!(size_of::<rF2TrackedDamage>(), 16);
        assert_eq!(size_of::<rF2VehScoringCapture>(), 8);
        assert_eq!(size_of::<rF2SessionTransitionCapture>(), 1036);
        assert_eq!(size_of::<rF2Telemetry>(), 241_680);
        assert_eq!(size_of::<rF2Scoring>(), 75_312);
        assert_eq!(size_of::<rF2Extended>(), 10_152);

        assert_eq!(offset_of!(rF2Extended, mVersion), 8);
        assert_eq!(offset_of!(rF2Extended, mSessionStarted), 8259);
        assert_eq!(offset_of!(rF2Extended, mSCRPluginDoubleFileType), 9724);
        assert_eq!(offset_of!(rF2VehicleScoring, mFlag), 504);
        assert_eq!(offset_of!(rF2VehicleTelemetry, mWheels), 848);
        assert_eq!(offset_of!(rF2ScoringInfo, mNumVehicles), 104);
    }

    #[test]
    fn chaines_c() {
        assert_eq!(cbytestring(b"3.7.15.1\0\0\0\0"), "3.7.15.1");
        assert_eq!(cbytestring(b"Jos\xe9  \0xx"), "José");
        assert_eq!(cbytestring(b"\x80uro"), "€uro");
    }

    #[test]
    fn verification_version() {
        let mut ext: Box<rF2Extended> = unsafe { Box::new_zeroed().assume_init() };
        assert!(!version_check(&ext).1);
        ext.mVersion[..8].copy_from_slice(b"3.7.15.1");
        ext.is64bit = 1;
        assert!(version_check(&ext).1);
        ext.mVersion[..8].copy_from_slice(b"3.5.00.0");
        assert!(!version_check(&ext).1);
    }
}
