//! 3D scene: character mesh, lights, orbit camera, live morph updates.

use bevy::{
    asset::RenderAssetUsages,
    camera::{visibility::RenderLayers, CameraOutputMode, Viewport},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{BlendState, Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};
use bevy_egui::PrimaryEguiContext;

use crate::editor::Editor;

/// Region highlight (linear RGB). Kept in the same blue family as `theme::ACCENT`.
pub const HIGHLIGHT: [f32; 3] = [0.08, 0.42, 1.0];

#[derive(Component)]
pub struct Character;

#[derive(Component)]
pub struct ViewportCamera;

/// Orbit camera state: target point, yaw/pitch (radians), distance (m).
#[derive(Resource)]
pub struct Orbit {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Orbit {
    pub fn full_body(height: f32) -> Self {
        Self {
            target: Vec3::new(0.0, height * 0.52, 0.0),
            yaw: 0.35,
            pitch: 0.05,
            distance: height * 1.9,
        }
    }
    pub fn head(height: f32) -> Self {
        Self {
            target: Vec3::new(0.0, height * 0.92, 0.0),
            yaw: 0.6,
            pitch: 0.02,
            distance: height * 0.5,
        }
    }
    /// Standalone heads can be offset from the origin in the source file.
    /// Both frame commands must aim at their actual centre, even while unlinked.
    pub fn frame(ed: &Editor, height: f32, head: bool) -> Self {
        if let Some(frame) = &ed.gnm.snapshot {
            if !head || frame.recipe.variant != "body" {
                let (lo, hi) = oxy_io::makehuman::bounds(&frame.positions);
                let span = (hi - lo).max_element().max(0.1);
                let mut orbit = Self::full_body(span);
                orbit.target = Vec3::from_array(((lo + hi) * 0.5).to_array());
                return orbit;
            }
        }
        if head {
            Self::head(height)
        } else {
            Self::full_body(height)
        }
    }

    fn transform(&self) -> Transform {
        let rot = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0);
        let eye = self.target + rot * Vec3::new(0.0, 0.0, self.distance);
        Transform::from_translation(eye).looking_at(self.target, Vec3::Y)
    }
}

/// Central (3D) region of the window in logical pixels, reported by the UI.
#[derive(Resource, Default, Clone, Copy)]
pub struct ViewportRect {
    pub min: Vec2,
    pub max: Vec2,
}

/// Current character height (m), updated after each evaluation.
#[derive(Resource)]
pub struct CharacterHeight(pub f32);

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    editor: Res<Editor>,
    mut egui_settings: ResMut<bevy_egui::EguiGlobalSettings>,
) {
    // We spawn the egui camera ourselves (see below).
    egui_settings.auto_create_primary_context = false;
    let [r, g, b] = editor.skin;
    commands.spawn((
        Character,
        bevy::camera::visibility::NoFrustumCulling,
        Mesh3d(meshes.add(body_mesh(&editor.asset))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::linear_rgb(r, g, b),
            perceptual_roughness: 0.55,
            reflectance: 0.35,
            ..default()
        })),
    ));

    // Dark floor disc. A grid is drawn just above it (`draw_floor`) so the
    // viewport reads as a studio ground without an environment map, which
    // software renderers would not reflect anyway.
    commands.spawn((
        Mesh3d(meshes.add(Circle::new(2.6).mesh().resolution(96))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.012, 0.013, 0.016),
            perceptual_roughness: 1.0,
            metallic: 0.0,
            reflectance: 0.02,
            ..default()
        })),
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
    ));

    // Three-point lighting.
    for (dir, lux, color) in [
        (
            Vec3::new(-0.6, -0.5, -0.7),
            9000.0,
            Color::srgb(1.0, 0.97, 0.92),
        ), // key
        (
            Vec3::new(0.8, -0.2, -0.4),
            3000.0,
            Color::srgb(0.85, 0.9, 1.0),
        ), // fill
        (
            Vec3::new(0.2, -0.3, 1.0),
            6000.0,
            Color::srgb(0.9, 0.95, 1.0),
        ), // rim
    ] {
        commands.spawn((
            DirectionalLight {
                illuminance: lux,
                color,
                ..default()
            },
            Transform::default().looking_to(dir, Vec3::Y),
        ));
    }
    commands.insert_resource(GlobalAmbientLight {
        brightness: 250.0,
        ..default()
    });

    let orbit = Orbit::frame(&editor, 1.7, false);
    commands.spawn((ViewportCamera, Camera3d::default(), orbit.transform()));
    commands.insert_resource(orbit);

    // UI camera drawn on top of the whole window.
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Camera {
            order: 1,
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
    ));
}

fn body_mesh(asset: &oxy_io::CharacterAsset) -> Mesh {
    let base = &asset.mesh.base;
    // Draw the UV-seamed render mesh when the asset has one.
    let (n, indices) = match &asset.render {
        Some(r) => (r.vertex_count(), r.indices.clone()),
        None => (base.vertex_count(), base.indices.clone()),
    };
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; n]);
    if let Some(r) = &asset.render {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, r.uvs.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, 1.0]; n]);
    }
    mesh.insert_indices(Indices::U32(indices));

    mesh
}

/// Re-evaluate morphs and push positions/normals/highlight into the GPU mesh.
pub fn update_character(
    mut editor: ResMut<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut height: ResMut<CharacterHeight>,
    mut base_revision: Local<u64>,
    query: Single<(&Mesh3d, &MeshMaterial3d<StandardMaterial>), With<Character>>,
) {
    let (mesh_handle, mat_handle) = *query;
    if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
        // Textured skin carries the tone itself.
        let alpha = if editor.gnm.active() {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        };
        if mat.alpha_mode != alpha {
            mat.alpha_mode = alpha;
        }
        let c = if editor.gnm.active() || mat.base_color_texture.is_some() {
            Color::WHITE
        } else {
            let [r, g, b] = editor.skin;
            Color::linear_rgb(r, g, b)
        };
        if mat.base_color != c {
            mat.base_color = c;
        }
    }
    if !editor.dirty && !editor.highlight_dirty {
        return;
    }
    let Some(mut mesh) = meshes.get_mut(&mesh_handle.0) else {
        return;
    };
    let ed = &mut *editor;

    if *base_revision != ed.base_revision {
        *mesh = body_mesh(&ed.asset);
        *base_revision = ed.base_revision;
    }

    if ed.dirty {
        let weights = ed.asset.catalog.evaluate(&ed.params);
        let (dense, _) = oxy_morph::resolve(&ed.asset.mesh, &weights);
        ed.active_targets = dense
            .iter()
            .filter(|w| w.abs() >= oxy_mesh::WEIGHT_EPSILON)
            .count();
        // Morphed, floor-standing body + joints, then the selected pose.
        let mut ev = if let Some(frame) = &ed.gnm.snapshot {
            oxy_io::Evaluated {
                body: frame.positions.clone(),
                aux: vec![],
                joints: vec![],
                ground_offset: 0.,
            }
        } else {
            ed.asset.evaluate_full(&ed.params)
        };
        if !ed.expression.units.is_empty() {
            let face = ed.face_shapes(&ev.body);
            face.apply_expression(&ed.expression, &mut ev.body);
        }
        let (lo, hi) = oxy_io::makehuman::bounds(&ev.body);
        height.0 = hi.y - lo.y;
        let rest_normals = ed.asset.mesh.base.compute_normals(&ev.body);
        let (pos, normals) = ed.apply_pose(&ev, &rest_normals);
        if ed.gnm.active() {
            ed.eyes.clear();
            ed.eyes_dirty = true;
        } else {
            ed.update_eyes(&ev);
        }
        let (pos, normals) = match &ed.asset.render {
            Some(r) => {
                let (p, n) = (r.gather(&pos), r.gather(&normals));
                let t = oxy_mesh::compute_tangents(&p, &n, &r.uvs, &r.indices);
                mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, t);
                (p, n)
            }
            None => (pos, normals),
        };
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            pos.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            normals.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        let body_now = ev.body.clone();
        let refit = !ed.worn.is_empty()
            || ed
                .accessories
                .iter()
                .any(|a| a.visible && a.settings.method != oxy_fit::FitMethod::Rigid);
        if refit {
            ed.refit_clothing(&body_now);
        } else {
            ed.body_hidden.clear();
            if !ed.accessories.is_empty() {
                ed.accessories_dirty = true;
            }
        }
        ed.rest_body = body_now;
        let full_index = match &ed.asset.render {
            Some(r) => r.indices.clone(),
            None => ed.asset.mesh.base.indices.clone(),
        };
        mesh.insert_indices(Indices::U32(oxy_fit::without_triangles(
            &full_index,
            &ed.body_hidden,
        )));
        ed.dirty = false;
    }

    if ed.highlight_dirty {
        if let (true, Some(render)) = (ed.gnm.active(), &ed.asset.render) {
            let colors: Vec<_> = render
                .uvs
                .iter()
                .map(|uv| {
                    let color = oxy_io::gnm::tile_color(uv[0] as usize);
                    if ed.gnm.clay && color[3] > 0. {
                        [0.58, 0.55, 0.51, 1.]
                    } else {
                        color
                    }
                })
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
            ed.highlight_dirty = false;
            return;
        }
        let n = ed.asset.mesh.base.vertex_count();
        let mut amount = vec![0.0f32; n];
        if let Some(id) = &ed.hovered {
            let names: Vec<String> = if id.starts_with(oxy_io::expression::PREFIX) {
                vec![id.clone()]
            } else {
                ed.asset
                    .catalog
                    .targets_for(id)
                    .into_iter()
                    .map(String::from)
                    .collect()
            };
            for name in &names {
                if let Some(t) = ed
                    .asset
                    .mesh
                    .target_index(name)
                    .map(|i| &ed.asset.mesh.targets[i])
                {
                    for (&i, d) in t.indices.iter().zip(&t.deltas) {
                        amount[i as usize] += d.length();
                    }
                }
            }
        }
        let max = amount.iter().copied().fold(0.0f32, f32::max);
        let colors: Vec<[f32; 4]> = amount
            .iter()
            .map(|&a| {
                let t = if max > 0.0 {
                    (a / max).sqrt().min(1.0) * 0.85
                } else {
                    0.0
                };
                let c = Vec3::ONE.lerp(Vec3::from_array(HIGHLIGHT) * 1.6, t);
                [c.x, c.y, c.z, 1.0]
            })
            .collect();
        let colors = match &ed.asset.render {
            Some(r) => r.gather(&colors),
            None => colors,
        };
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        ed.highlight_dirty = false;
    }
}

/// Orbit (left drag), pan (right/middle drag), zoom (wheel) — only over the viewport.
pub fn orbit_controls(
    pose: Res<crate::viewport_pose::PoseGesture>,
    mut orbit: ResMut<Orbit>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    rect: Res<ViewportRect>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let inside = window.cursor_position().is_some_and(|c| {
        c.x >= rect.min.x && c.y >= rect.min.y && c.x <= rect.max.x && c.y <= rect.max.y
    });
    if !inside || pose.active() {
        return;
    }
    let d = motion.delta;
    if buttons.pressed(MouseButton::Left) {
        orbit.yaw -= d.x * 0.008;
        orbit.pitch = (orbit.pitch + d.y * 0.006).clamp(-1.4, 1.4);
    } else if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
        let rot = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
        let k = orbit.distance * 0.0015;
        orbit.target += rot * Vec3::new(-d.x * k, d.y * k, 0.0);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    if lines != 0.0 {
        orbit.distance = (orbit.distance * (1.0 - lines * 0.1)).clamp(0.15, 8.0);
    }
}

/// Apply the orbit transform and restrict the 3D camera to the central region.
pub fn apply_camera(
    orbit: Res<Orbit>,
    rect: Res<ViewportRect>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut cam: Single<(&mut Transform, &mut Camera), With<ViewportCamera>>,
) {
    *cam.0 = orbit.transform();
    let s = window.scale_factor();
    let size = (rect.max - rect.min) * s;
    if size.x < 8.0 || size.y < 8.0 {
        return;
    }
    let pos = (rect.min * s).as_uvec2();
    let phys = UVec2::new(window.physical_width(), window.physical_height());
    let size = size.as_uvec2().min(phys.saturating_sub(pos));
    cam.1.viewport = Some(Viewport {
        physical_position: pos,
        physical_size: size,
        ..default()
    });
}

#[derive(Component)]
pub struct AccessoryMesh;

pub use oxy_io::export::{accessory_colors, ACCESSORY_CLAY};

/// Re-spawn accessory meshes after an import, delete or visibility change.
pub fn sync_accessories(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing: Query<Entity, With<AccessoryMesh>>,
) {
    if !editor.accessories_dirty {
        return;
    }
    editor.accessories_dirty = false;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let ed = &mut *editor;
    for item in ed.accessories.iter_mut().filter(|a| a.visible) {
        let flat: Vec<u32> = item.acc.triangles.iter().flatten().copied().collect();
        let Ok(m) = oxy_mesh::Mesh::new(item.acc.positions.clone(), flat.clone()) else {
            continue;
        };
        let mut positions = item
            .fitted
            .clone()
            .unwrap_or_else(|| item.acc.positions.clone());
        let mut normals = m.compute_normals(&positions);
        // Follow the current pose using weights transferred from the body.
        if let (Some(rig), false) = (&ed.asset.rig, ed.skin_mats.is_empty()) {
            if item.influences.is_none() && !ed.rest_body.is_empty() {
                item.influences = Some(oxy_rig::transfer_nearest(
                    &ed.rest_body,
                    &rig.skin,
                    &positions,
                ));
            }
            if let Some(inf) = &item.influences {
                (positions, normals) = oxy_rig::skin_with(inf, &positions, &normals, &ed.skin_mats);
            }
        }
        let a = &item.acc;
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            positions.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            normals.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        let painted = accessory_colors(a);
        if let Some(c) = painted.clone() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, c);
        }
        mesh.insert_indices(Indices::U32(flat));
        let [r, g, b] = if painted.is_some() {
            [1.0; 3]
        } else {
            ACCESSORY_CLAY
        };
        commands.spawn((
            AccessoryMesh,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::linear_rgb(r, g, b),
                perceptual_roughness: 0.6,
                double_sided: true,
                cull_mode: None,
                ..default()
            })),
        ));
    }
}

#[derive(Component)]
pub struct ClothingMesh;

fn rgba_image(img: &oxy_material::Image, srgb: bool) -> Image {
    Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.rgba.clone(),
        if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::default(),
    )
}

/// Re-spawn fitted garments and hair after a refit or a wardrobe edit.
pub fn sync_clothing(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing: Query<Entity, With<ClothingMesh>>,
) {
    if !editor.clothing_dirty {
        return;
    }
    editor.clothing_dirty = false;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let ed = &mut *editor;
    for item in ed.worn.iter().filter(|w| w.settings.visible) {
        let positions = if item.fitted.len() == item.mesh.positions.len() {
            item.fitted.clone()
        } else {
            item.mesh.positions.clone()
        };
        let indices = oxy_fit::without_triangles(&item.mesh.flat_indices(), &item.hidden_self);
        let Ok(m) = oxy_mesh::Mesh::new(positions.clone(), indices.clone()) else {
            continue;
        };
        let mut normals = m.compute_normals(&positions);
        let mut posed = positions;
        if !item.skin.is_empty() && !ed.skin_mats.is_empty() {
            (posed, normals) = oxy_rig::skin_with(&item.skin, &posed, &normals, &ed.skin_mats);
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let hair = item.kind == oxy_fit::ItemKind::Hair;
        if hair && item.mesh.uvs.len() == posed.len() {
            let t = oxy_mesh::compute_tangents(&posed, &normals, &item.mesh.uvs, &indices);
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, t);
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, item.mesh.uvs.clone());
        } else if item.mesh.uvs.len() == posed.len() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, item.mesh.uvs.clone());
        }
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            posed.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            normals.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        mesh.insert_indices(Indices::U32(indices));
        let material = if hair {
            let maps = oxy_material::hair::strand_textures(item.color, 256);
            let albedo = images.add(rgba_image(&maps.albedo, true));
            let normal = images.add(rgba_image(&maps.normal, false));
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(albedo),
                normal_map_texture: Some(normal),
                alpha_mode: AlphaMode::Mask(0.5),
                double_sided: true,
                cull_mode: None,
                perceptual_roughness: 0.45,
                ..default()
            })
        } else {
            let [r, g, b] = item.color;
            materials.add(StandardMaterial {
                base_color: Color::linear_rgb(r, g, b),
                perceptual_roughness: 0.72,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        };
        commands.spawn((
            ClothingMesh,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
        ));
    }
}

/// Draw the posed skeleton on top of the character.
/// Gizmos draw on top of the mesh, slightly thicker than the default.
pub fn configure_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    config.depth_bias = -1.0;
    config.line.width = 2.0;
}

/// Ground grid, just above the floor disc. Major lines every metre.
pub fn draw_floor(mut gizmos: Gizmos) {
    let y = 0.002;
    let n = 12i32;
    let step = 0.25;
    let extent = n as f32 * step;
    let minor = Color::srgba(0.55, 0.62, 0.74, 0.22);
    let major = Color::srgba(0.65, 0.74, 0.88, 0.42);
    for i in -n..=n {
        let x = i as f32 * step;
        let color = if i % 4 == 0 { major } else { minor };
        gizmos.line(Vec3::new(x, y, -extent), Vec3::new(x, y, extent), color);
        gizmos.line(Vec3::new(-extent, y, x), Vec3::new(extent, y, x), color);
    }
}

pub fn draw_skeleton(editor: Res<Editor>, mut gizmos: Gizmos) {
    if !editor.show_skeleton {
        return;
    }
    if editor.gnm.active() {
        let Some(shape) = &editor.gnm.shape else {
            return;
        };
        let joints = &editor.gnm.joints;
        for (index, (bone, p)) in shape.bones().iter().zip(joints).enumerate() {
            let point = Vec3::from_array(p.to_array());
            let selected = editor.gnm.joint == index;
            let color = if selected {
                Color::srgb(0.25, 0.8, 1.)
            } else {
                Color::srgb(1., 0.72, 0.2)
            };
            if let Some(parent) = bone.parent {
                gizmos.line(Vec3::from_array(joints[parent].to_array()), point, color);
            }
            gizmos.sphere(
                Isometry3d::from_translation(point),
                if selected { 0.012 } else { 0.005 },
                color,
            );
        }
        return;
    }
    for (index, (a, b)) in editor.skeleton_lines.iter().enumerate() {
        let selected = editor.selected_bone == Some(index);
        let color = if selected {
            Color::srgb(0.25, 0.8, 1.0)
        } else {
            Color::srgb(1.0, 0.72, 0.2)
        };
        let (a, b) = (Vec3::from_array(*a), Vec3::from_array(*b));
        gizmos.line(a, b, color);
        gizmos.sphere(
            Isometry3d::from_translation(a),
            if selected { 0.012 } else { 0.006 },
            color,
        );
    }
}
