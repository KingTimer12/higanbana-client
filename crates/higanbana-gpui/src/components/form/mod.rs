//! Componentes do grupo `form`: Form/Field, Input, NumberInput, PasswordInput, FileField,
//! KeyValueList, SegmentedControl, ColorSwatches, Checkbox, Switch e Slider (shadcn/ui new-york).
//!
//! O estado mora na view; o componente recebe o valor atual e devolve mudanças por
//! callbacks (`on_change`). Todos viram `Element<V>` via `Component::render(cx)`.
mod checkbox;
mod color_swatches;
mod file_field;
#[allow(clippy::module_inception)]
mod form;
mod input;
mod key_value_list;
mod key_value_state;
mod number_input;
mod number_value;
pub(crate) mod input_keys;
pub(crate) mod password;
mod password_input;
mod password_state;
mod radio;
mod segmented;
mod shortcut_recorder;
mod shortcut_state;
mod slider;
mod slider_value;
mod style;
mod switch;
mod textarea;

#[cfg(test)]
pub(crate) mod test_util;
#[cfg(test)]
mod tests_form;
#[cfg(test)]
mod tests_input;
#[cfg(test)]
mod tests_key_value;
#[cfg(test)]
mod tests_number;
#[cfg(test)]
mod tests_segmented;
#[cfg(test)]
mod tests_shortcut;
#[cfg(test)]
mod tests_password;
#[cfg(test)]
mod tests_slider;
#[cfg(test)]
mod tests_toggle;
#[cfg(test)]
mod tests_textarea;
#[cfg(test)]
mod tests_radio;
#[cfg(test)]
mod tests_color_swatches;

pub use checkbox::{CheckState, Checkbox};
pub use color_swatches::ColorSwatches;
pub use file_field::FileField;
pub use shortcut_recorder::ShortcutRecorder;
pub use shortcut_state::{find_conflict, is_modifier_key, RecordOutcome, ShortcutRecorderState};
pub use form::{first_invalid, Field, Form, FormSection, FormState, LabelPosition, SECTION_COLLAPSE};
pub use input::Input;
pub use key_value_list::KeyValueList;
pub use key_value_state::{reorder_index, KeyValueRow, KeyValueState};
pub use number_input::{NumberInput, NumberState};
pub use number_value::{parse_number, NumberRange};
pub use password_input::{PasswordInput, SAVED_PLACEHOLDER};
pub use password_state::{shake_offset, PasswordState, Strength, SHAKE_DURATION};
pub use radio::RadioGroup;
pub use segmented::{segment_key, SegmentedControl, SEGMENT_SPRING};
pub use slider::Slider;
pub use switch::Switch;
pub use textarea::{is_submit_key, TextArea};
