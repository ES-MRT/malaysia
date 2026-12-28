use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, PoisonError};

use smithay::output::{Output, WeakOutput};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_management_output_v1::{
    self, WpColorManagementOutputV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_management_surface_feedback_v1::{
    self, WpColorManagementSurfaceFeedbackV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_management_surface_v1::{
    self, WpColorManagementSurfaceV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    self, Feature, Primaries, RenderIntent, TransferFunction, WpColorManagerV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_image_description_creator_params_v1::{
    self, WpImageDescriptionCreatorParamsV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_image_description_info_v1::{
    self, WpImageDescriptionInfoV1,
};
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_image_description_v1::{
    self, Cause, WpImageDescriptionV1,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, DisplayHandle, New, Resource, WEnum, Weak,
};
use smithay::wayland::compositor::{Cacheable, SurfaceData, with_states};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::state::State;
use crate::windows::frame::Window;

pub const VERSION: u32 = 1;

const PQ_RANGE: u32 = 10_000;
const TRANSFERS: [TransferFunction; 3] = [
    TransferFunction::Gamma22,
    TransferFunction::Srgb,
    TransferFunction::St2084Pq,
];
const SRGB_CHROMATICITIES: [i32; 8] = [
    640_000, 330_000, 300_000, 600_000, 150_000, 60_000, 312_700, 329_000,
];
const BT2020_CHROMATICITIES: [i32; 8] = [
    708_000, 292_000, 170_000, 797_000, 131_000, 46_000, 312_700, 329_000,
];

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
struct Luminances {
    least: u32,
    most: u32,
    white: u32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub struct Description {
    pq: bool,
    wide: bool,
    luminances: Luminances,
    peak: u32,
}

impl Default for Description {
    fn default() -> Description {
        Description::new(false, false, None)
    }
}

impl Description {
    fn new(pq: bool, wide: bool, luminances: Option<Luminances>) -> Description {
        let usual = match pq {
            true => Luminances {
                least: 50,
                most: PQ_RANGE,
                white: 203,
            },
            false => Luminances {
                least: 2_000,
                most: 80,
                white: 80,
            },
        };
        let mut luminances = luminances.unwrap_or(usual);
        if pq {
            luminances.most = luminances.least / 10_000 + PQ_RANGE;
        }
        Description {
            pq,
            wide,
            luminances,
            peak: luminances.most,
        }
    }

    pub fn high_range(white: u16, peak: u16) -> Description {
        let luminances = Luminances {
            least: 50,
            most: PQ_RANGE,
            white: white.into(),
        };
        Description {
            peak: peak.into(),
            ..Description::new(true, true, Some(luminances))
        }
    }

    pub fn decoding(&self) -> Option<[f32; 3]> {
        let Luminances { most, white, .. } = self.luminances;
        (self.pq || self.wide || most != white).then(|| {
            let flag = |on| f32::from(u8::from(on));
            [flag(self.pq), flag(self.wide), most as f32 / white as f32]
        })
    }

    fn identity(&self) -> u32 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish() as u32 | 1
    }

    fn send(&self, info: &WpImageDescriptionInfoV1) {
        let (primaries, chromaticities) = match self.wide {
            true => (Primaries::Bt2020, BT2020_CHROMATICITIES),
            false => (Primaries::Srgb, SRGB_CHROMATICITIES),
        };
        let transfer = match self.pq {
            true => TransferFunction::St2084Pq,
            false => TransferFunction::Gamma22,
        };
        let Luminances { least, most, white } = self.luminances;
        let [rx, ry, gx, gy, bx, by, wx, wy] = chromaticities;
        info.primaries(rx, ry, gx, gy, bx, by, wx, wy);
        info.primaries_named(primaries);
        info.tf_named(transfer);
        info.luminances(least, most, white);
        info.target_primaries(rx, ry, gx, gy, bx, by, wx, wy);
        info.target_luminance(least, self.peak);
        info.done();
    }
}

#[derive(Clone, Copy, Default)]
struct Described(Option<Description>);

impl Cacheable for Described {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        *into = self;
    }
}

pub fn decoding(states: &SurfaceData) -> Option<[f32; 3]> {
    states
        .cached_state
        .get::<Described>()
        .current()
        .0
        .and_then(|description| description.decoding())
}

#[derive(Default)]
struct Managed(Cell<bool>);

#[derive(Default)]
struct Preferred {
    description: Cell<Description>,
    listeners: RefCell<Vec<WpColorManagementSurfaceFeedbackV1>>,
}

#[derive(Default)]
struct Shown {
    description: Mutex<Description>,
    listeners: Mutex<Vec<WpColorManagementOutputV1>>,
}

pub fn description_of(output: &Output) -> Description {
    output
        .user_data()
        .get::<Shown>()
        .map_or_else(Description::default, |shown| {
            *shown
                .description
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        })
}

pub fn describe(output: &Output, description: Description) {
    if description_of(output) == description {
        return;
    }
    let shown = output.user_data().get_or_insert_threadsafe(Shown::default);
    *shown
        .description
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = description;
    for listener in shown
        .listeners
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
    {
        listener.image_description_changed();
    }
    output.change_current_state(None, None, None, None);
}

pub fn carries_high_range(window: &Window) -> bool {
    let mut found = false;
    window.with_surfaces(|_, states| {
        let described = *states.cached_state.get::<Described>().current();
        found |= described.0.is_some_and(|description| description.pq);
    });
    found
}

pub fn prefer(states: &SurfaceData, description: Description) {
    let Some(preferred) = states.data_map.get::<Preferred>() else {
        return;
    };
    if preferred.description.replace(description) != description {
        for listener in preferred.listeners.borrow().iter() {
            listener.preferred_changed(description.identity());
        }
    }
}

pub struct ColorManager;

impl GlobalDispatch2<WpColorManagerV1, State> for ColorManager {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<WpColorManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let manager = data_init.init(resource, ColorManager);
        manager.supported_intent(RenderIntent::Perceptual);
        manager.supported_feature(Feature::Parametric);
        manager.supported_feature(Feature::SetLuminances);
        for transfer in TRANSFERS {
            manager.supported_tf_named(transfer);
        }
        manager.supported_primaries_named(Primaries::Srgb);
        manager.supported_primaries_named(Primaries::Bt2020);
        manager.done();
    }
}

impl Dispatch2<WpColorManagerV1, State> for ColorManager {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &WpColorManagerV1,
        request: wp_color_manager_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            wp_color_manager_v1::Request::GetOutput { id, output } => {
                let output = Output::from_resource(&output);
                let listener =
                    data_init.init(id, OutputColor(output.as_ref().map(Output::downgrade)));
                let Some(output) = output else {
                    return;
                };
                let shown = output.user_data().get_or_insert_threadsafe(Shown::default);
                let mut listeners = shown
                    .listeners
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                listeners.retain(Resource::is_alive);
                listeners.push(listener);
            }
            wp_color_manager_v1::Request::GetSurface { id, surface } => {
                let taken = with_states(&surface, |states| {
                    let managed = states.data_map.get_or_insert(Managed::default);
                    managed.0.replace(true)
                });
                if taken {
                    return resource.post_error(
                        wp_color_manager_v1::Error::SurfaceExists,
                        "the surface has a color management object",
                    );
                }
                data_init.init(id, SurfaceColor(surface.downgrade()));
            }
            wp_color_manager_v1::Request::GetSurfaceFeedback { id, surface } => {
                let listener = data_init.init(id, Feedback(surface.downgrade()));
                let description = description_of(&state.output);
                with_states(&surface, |states| {
                    let preferred = states.data_map.get_or_insert(|| Preferred {
                        description: Cell::new(description),
                        ..Preferred::default()
                    });
                    let mut listeners = preferred.listeners.borrow_mut();
                    listeners.retain(Resource::is_alive);
                    listeners.push(listener);
                });
            }
            wp_color_manager_v1::Request::CreateParametricCreator { obj } => {
                data_init.init(obj, Creator::default());
            }
            wp_color_manager_v1::Request::CreateIccCreator { .. }
            | wp_color_manager_v1::Request::CreateWindowsScrgb { .. } => resource.post_error(
                wp_color_manager_v1::Error::UnsupportedFeature,
                "only parametric image descriptions are supported",
            ),
            _ => {}
        }
    }
}

struct OutputColor(Option<WeakOutput>);

impl Dispatch2<WpColorManagementOutputV1, State> for OutputColor {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &WpColorManagementOutputV1,
        request: wp_color_management_output_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let wp_color_management_output_v1::Request::GetImageDescription { image_description } =
            request
        {
            let output = self.0.as_ref().and_then(WeakOutput::upgrade);
            let made = Image {
                description: output.as_ref().map(description_of),
                told: true,
            };
            let ready = made.description;
            let image = data_init.init(image_description, made);
            match ready {
                Some(description) => image.ready(description.identity()),
                None => image.failed(Cause::NoOutput, "the display is gone".into()),
            }
        }
    }
}

struct SurfaceColor(Weak<WlSurface>);

impl SurfaceColor {
    fn set(&self, description: Option<Description>) -> bool {
        let Ok(surface) = self.0.upgrade() else {
            return false;
        };
        with_states(&surface, |states| {
            let mut described = states.cached_state.get::<Described>();
            described.pending().0 = description;
        });
        true
    }
}

impl Dispatch2<WpColorManagementSurfaceV1, State> for SurfaceColor {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        resource: &WpColorManagementSurfaceV1,
        request: wp_color_management_surface_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        let description = match request {
            wp_color_management_surface_v1::Request::SetImageDescription {
                image_description,
                render_intent,
            } => {
                if render_intent != WEnum::Value(RenderIntent::Perceptual) {
                    return resource.post_error(
                        wp_color_management_surface_v1::Error::RenderIntent,
                        "only the perceptual intent is supported",
                    );
                }
                let image = image_description.data::<Image>();
                let Some(description) = image.and_then(|image| image.description) else {
                    return resource.post_error(
                        wp_color_management_surface_v1::Error::ImageDescription,
                        "the image description is not ready",
                    );
                };
                Some(description)
            }
            wp_color_management_surface_v1::Request::UnsetImageDescription => None,
            wp_color_management_surface_v1::Request::Destroy => {
                self.set(None);
                if let Ok(surface) = self.0.upgrade() {
                    with_states(&surface, |states| {
                        states.data_map.get_or_insert(Managed::default).0.set(false)
                    });
                }
                return;
            }
            _ => return,
        };
        if !self.set(description) {
            resource.post_error(
                wp_color_management_surface_v1::Error::Inert,
                "the surface is gone",
            );
        }
    }
}

struct Feedback(Weak<WlSurface>);

impl Dispatch2<WpColorManagementSurfaceFeedbackV1, State> for Feedback {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        resource: &WpColorManagementSurfaceFeedbackV1,
        request: wp_color_management_surface_feedback_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        use wp_color_management_surface_feedback_v1::Request;

        let (Request::GetPreferred { image_description }
        | Request::GetPreferredParametric { image_description }) = request
        else {
            return;
        };
        let Ok(surface) = self.0.upgrade() else {
            return resource.post_error(
                wp_color_management_surface_feedback_v1::Error::Inert,
                "the surface is gone",
            );
        };
        let description = with_states(&surface, |states| {
            let preferred = states.data_map.get::<Preferred>();
            preferred.map_or_else(Description::default, |preferred| {
                preferred.description.get()
            })
        });
        let image = data_init.init(
            image_description,
            Image {
                description: Some(description),
                told: true,
            },
        );
        image.ready(description.identity());
    }
}

struct Image {
    description: Option<Description>,
    told: bool,
}

impl Dispatch2<WpImageDescriptionV1, State> for Image {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &WpImageDescriptionV1,
        request: wp_image_description_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let wp_image_description_v1::Request::GetInformation { information } = request else {
            return;
        };
        match self.description {
            Some(description) if self.told => {
                let information = data_init.init(information, Information);
                state
                    .loop_handle
                    .insert_idle(move |_| description.send(&information));
            }
            Some(_) => resource.post_error(
                wp_image_description_v1::Error::NoInformation,
                "the client made this image description",
            ),
            None => resource.post_error(
                wp_image_description_v1::Error::NotReady,
                "the image description is not ready",
            ),
        }
    }
}

struct Information;

impl Dispatch2<WpImageDescriptionInfoV1, State> for Information {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &WpImageDescriptionInfoV1,
        _request: wp_image_description_info_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
    }
}

#[derive(Default)]
struct Parameters {
    pq: Option<bool>,
    wide: Option<bool>,
    luminances: Option<Luminances>,
    brightest: Option<u32>,
    average: Option<u32>,
}

#[derive(Default)]
struct Creator(Mutex<Parameters>);

type Refusal = (wp_image_description_creator_params_v1::Error, &'static str);

fn set_once<T>(place: &mut Option<T>, value: T) -> Result<(), Refusal> {
    match place.replace(value) {
        Some(_) => Err((
            wp_image_description_creator_params_v1::Error::AlreadySet,
            "the property is already set",
        )),
        None => Ok(()),
    }
}

impl Parameters {
    fn description(&self) -> Result<Description, Refusal> {
        use wp_image_description_creator_params_v1::Error;

        let (Some(pq), Some(wide)) = (self.pq, self.wide) else {
            return Err((Error::IncompleteSet, "primaries or transfer are missing"));
        };
        let empty = |range: &Luminances| u64::from(range.most) * 10_000 <= u64::from(range.least);
        if !pq && self.luminances.as_ref().is_some_and(empty) {
            return Err((Error::InvalidLuminance, "the darkest level is the highest"));
        }
        let description = Description::new(pq, wide, self.luminances);
        let Luminances { least, most, .. } = description.luminances;
        let shown = |level: &u32| *level <= most && u64::from(*level) * 10_000 > u64::from(least);
        let levels = [self.brightest, self.average];
        if !levels.iter().flatten().all(shown)
            || self
                .brightest
                .zip(self.average)
                .is_some_and(|(brightest, average)| average > brightest)
        {
            return Err((Error::InvalidLuminance, "the light levels do not fit"));
        }
        Ok(description)
    }

    fn set(
        &mut self,
        request: wp_image_description_creator_params_v1::Request,
    ) -> Result<(), Refusal> {
        use wp_image_description_creator_params_v1::{Error, Request};

        match request {
            Request::SetTfNamed { tf } => match tf {
                WEnum::Value(transfer) if TRANSFERS.contains(&transfer) => {
                    set_once(&mut self.pq, transfer == TransferFunction::St2084Pq)
                }
                _ => Err((Error::InvalidTf, "the transfer function is not supported")),
            },
            Request::SetPrimariesNamed { primaries } => match primaries {
                WEnum::Value(Primaries::Srgb) => set_once(&mut self.wide, false),
                WEnum::Value(Primaries::Bt2020) => set_once(&mut self.wide, true),
                _ => Err((
                    Error::InvalidPrimariesNamed,
                    "the primaries are not supported",
                )),
            },
            Request::SetLuminances {
                min_lum: least,
                max_lum: most,
                reference_lum: white,
            } => {
                let over = |level: u32| u64::from(level) * 10_000 > u64::from(least);
                if !over(white) {
                    return Err((Error::InvalidLuminance, "the darkest level is the highest"));
                }
                set_once(&mut self.luminances, Luminances { least, most, white })
            }
            Request::SetMaxCll { max_cll } => set_once(&mut self.brightest, max_cll),
            Request::SetMaxFall { max_fall } => set_once(&mut self.average, max_fall),
            _ => Err((Error::UnsupportedFeature, "the feature is not supported")),
        }
    }
}

impl Dispatch2<WpImageDescriptionCreatorParamsV1, State> for Creator {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        resource: &WpImageDescriptionCreatorParamsV1,
        request: wp_image_description_creator_params_v1::Request,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let mut parameters = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let done = match request {
            wp_image_description_creator_params_v1::Request::Create { image_description } => {
                parameters.description().map(|description| {
                    let image = Image {
                        description: Some(description),
                        told: false,
                    };
                    data_init
                        .init(image_description, image)
                        .ready(description.identity());
                })
            }
            request => parameters.set(request),
        };
        if let Err((error, reason)) = done {
            resource.post_error(error, reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_srgb_is_drawn_as_it_comes_and_pq_puts_its_reference_white_at_one() {
        assert_eq!(Description::default().decoding(), None);
        let [pq, wide, gain] = Description::new(true, true, None).decoding().unwrap();
        assert_eq!((pq, wide), (1.0, 1.0));
        assert!((gain * 203.0 - 10_000.0).abs() < 0.01);
        let brighter = Luminances {
            least: 0,
            most: 400,
            white: 100,
        };
        let brighter = Description::new(false, false, Some(brighter));
        assert_eq!(brighter.decoding(), Some([0.0, 0.0, 4.0]));
    }

    #[test]
    fn a_description_needs_both_its_parts_and_light_levels_inside_its_range() {
        let mut parameters = Parameters {
            pq: Some(true),
            ..Parameters::default()
        };
        assert!(parameters.description().is_err());
        parameters.wide = Some(true);
        parameters.brightest = Some(1_000);
        parameters.average = Some(400);
        assert!(parameters.description().is_ok());
        parameters.average = Some(1_200);
        assert!(parameters.description().is_err());
    }
}
