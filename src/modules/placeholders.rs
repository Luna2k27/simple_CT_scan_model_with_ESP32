use crate::core::navigation::{module_ids, ModuleCategory};
use crate::modules::common::{PlaceholderLayout, PlaceholderModule};

pub fn laser_detection_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::LASER_DETECTION,
        title: "Laser Detection",
        icon: "laser",
        category: ModuleCategory::ImageProcessing,
        description: "Sub-pixel laser stripe extraction, thresholding, and noise filtering.",
        empty_title: "No Laser Line Data",
        empty_subtitle: "Provide captured camera frames or connect a camera backend to test stripe extraction.",
        planned_capabilities: &[
            "HSV / Red-channel threshold tuning",
            "Center-of-gravity sub-pixel peak detection",
            "ROI masking and ambient light subtraction",
        ],
        layout: PlaceholderLayout::Viewport,
    }
}

pub fn calibration_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::CALIBRATION,
        title: "Calibration",
        icon: "calibration",
        category: ModuleCategory::ImageProcessing,
        description: "Camera intrinsic calibration, laser plane estimation, and turntable axis alignment.",
        empty_title: "Calibration Not Loaded",
        empty_subtitle: "Capture checkerboard calibration targets to compute camera-laser geometry.",
        planned_capabilities: &[
            "Checkerboard / ChArUco intrinsic solver",
            "Laser plane triangulation calibration",
            "Turntable rotation axis estimation",
        ],
        layout: PlaceholderLayout::Viewport,
    }
}

pub fn reconstruction_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::RECONSTRUCTION,
        title: "Reconstruction",
        icon: "reconstruction",
        category: ModuleCategory::ImageProcessing,
        description: "3D triangulation, point cloud registration, and outlier removal.",
        empty_title: "No Scan Frames Queued",
        empty_subtitle: "Run a scan or import frame sequences to reconstruct 3D point clouds.",
        planned_capabilities: &[
            "Ray-plane triangulation from calibrated poses",
            "Statistical outlier removal and voxel downsampling",
            "Multi-angle ICP alignment",
        ],
        layout: PlaceholderLayout::StandardCard,
    }
}

pub fn mesh_generator_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::MESH_GENERATOR,
        title: "Mesh Generator",
        icon: "mesh",
        category: ModuleCategory::ImageProcessing,
        description: "Surface reconstruction from point clouds to watertight STL/OBJ/PLY meshes.",
        empty_title: "No Point Cloud Selected",
        empty_subtitle: "Load or reconstruct a point cloud before generating triangle meshes.",
        planned_capabilities: &[
            "Normal estimation and orientation",
            "Poisson / Ball-pivoting surface meshing",
            "Mesh decimation and STL/OBJ export",
        ],
        layout: PlaceholderLayout::StandardCard,
    }
}

pub fn device_configuration_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::DEVICE_CONFIGURATION,
        title: "Device Configuration",
        icon: "device_config",
        category: ModuleCategory::Hardware,
        description: "Controller firmware parameters, microstepping ratios, and laser PWM settings.",
        empty_title: "No Controller Profile Loaded",
        empty_subtitle: "Connect a scanner controller to read or flash EEPROM device settings.",
        planned_capabilities: &[
            "Steps-per-revolution and gear ratio calibration",
            "Laser TTL / PWM intensity limits",
            "Endstop polarity and homing speed profiles",
        ],
        layout: PlaceholderLayout::StandardCard,
    }
}

pub fn measurement_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::MEASUREMENT,
        title: "Measurement",
        icon: "measurement",
        category: ModuleCategory::AdvancedTools,
        description: "Point-to-point distance, radius, angle, and bounding-box metrology tools.",
        empty_title: "No Model Loaded for Measurement",
        empty_subtitle: "Open a point cloud or mesh to place geometric inspection probes.",
        planned_capabilities: &[
            "Point-to-point Euclidean caliper",
            "Cross-section diameter and thickness check",
            "CSV metrology report export",
        ],
        layout: PlaceholderLayout::Viewport,
    }
}

pub fn point_cloud_editor_module() -> PlaceholderModule {
    PlaceholderModule {
        id: module_ids::POINT_CLOUD_EDITOR,
        title: "Point Cloud Editor",
        icon: "editor",
        category: ModuleCategory::AdvancedTools,
        description: "Interactive selection, cropping, noise cleanup, and coordinate transforms.",
        empty_title: "No Point Cloud Active",
        empty_subtitle: "Load a point cloud from Data Manager to edit or crop points.",
        planned_capabilities: &[
            "Lasso / bounding-box point selection",
            "Ground plane removal",
            "Coordinate origin alignment",
        ],
        layout: PlaceholderLayout::Viewport,
    }
}
