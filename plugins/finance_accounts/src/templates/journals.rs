use frunk::Generic;
use maud::{Markup, html};

use lariv_core::components::picker::RenderPickerSelect;
use lariv_core::components::{
    ButtonDeletePost, ButtonModalForm, ButtonSubmit, Crumb, DetailHeader, FieldLink, FieldText, FieldTitle,
    FilterClauseView, FormOpts, ListFilterBuilder, ObjectList, ShellChrome, TableButtonFilter,
    TableColumnHeader, TableRow, breadcrumbs, button_delete_post_route, button_modal_form, button_submit, column_sort_url,
    container_column, container_row, data_table_list, data_table_list_refresh, detail,
    detail_header, field_link, field_text, field_title, form, form_hx_get_picker_route,
    form_hx_get_route, form_hx_post_route, form_hx_post_url, label, list_filter_builder,
    modal_keyed, row_attr_navigate_route, row_attr_select, sort_indicator, table_button_filter,
};
use lariv_core::html_form::{CsrfToken, FormCtx, HtmlForm};
use lariv_core::list_filters::{FilterField, FilterRowError};
use lariv_core::template::{RenderAppPane, RenderTemplate};
use lariv_core::web::{modal_create_post_url, modal_edit_post_url};

use crate::scope::JOURNAL_FISCAL_YEAR_COOKIE;
use lariv_plugin_finance_common::environment::{
    FiscalYearOption, fiscal_year_environment_selector,
};

use crate::{
    entities::journal,
    forms::{
        JournalCreateForm, JournalCreateFormField, JournalEntryForm, JournalEntryFormField,
        JournalEntryLinesForm, JournalEntryLinesFormField, JournalForm, JournalFormField,
        JournalGenerateForm, JournalGenerateFormField,
    },
    keys::{
        JOURNAL_CREATE_MODAL, JOURNAL_DELETE_MODAL, JOURNAL_EDIT_MODAL, JOURNAL_ENTRY_CREATE_MODAL,
        JOURNAL_ENTRY_DELETE_MODAL, JOURNAL_ENTRY_EDIT_MODAL, JOURNAL_ENTRY_SELECT_MODAL,
        JOURNAL_ENTRY_SELECT_TABLE, JOURNAL_GENERATE_MODAL, JOURNAL_SELECT_MODAL,
        JOURNAL_REGENERATE_MODAL, JOURNAL_SELECT_TABLE, JOURNAL_TABLE,
    },
    routes::{
        AccountDetailRouteTag, JournalCopyPostRouteTag, JournalCreateGetRouteTag, JournalCreatePostRouteTag,
        JournalDeleteGetRouteTag, JournalDetailRouteTag, JournalEditGetRouteTag,
        JournalEditPostRouteTag, JournalEntryCreateGetRouteTag, JournalEntryCreatePostRouteTag,
        JournalEntryDeleteGetRouteTag, JournalEntryDeletePostRouteTag, JournalEntryDetailRouteTag,
        JournalEntryEditGetRouteTag, JournalEntryEditPostRouteTag, JournalGenerateGetRouteTag,
        JournalGeneratePostRouteTag, JournalListRouteTag, JournalRegenerateGetRouteTag,
        JournalRegeneratePostRouteTag, JournalSelectRouteTag,
    },
};

use super::common::{
    app_scaffold, app_scaffold_with_sidebar, layout_main_with_crumbs,
    layout_with_entity_sidebar_crumbs, layout_with_sidebar_crumbs, render_pagination,
    render_picker_pagination,
};
use crate::accounting_detail_menu::{DetailMenuNavItem, detail_sidebar_menu};

fn journals_list_crumbs() -> Markup {
    breadcrumbs(&[Crumb {
        label: "Journals",
        href: None,
    }])
}

fn journal_crumbs(id: i64, name: &str, action: Option<&str>) -> Markup {
    let list_url = JournalListRouteTag.url();
    let detail_url = JournalDetailRouteTag::new(id).url();
    match action {
        None => breadcrumbs(&[
            Crumb {
                label: "Journals",
                href: Some(&list_url),
            },
            Crumb {
                label: name,
                href: None,
            },
        ]),
        Some(act) => breadcrumbs(&[
            Crumb {
                label: "Journals",
                href: Some(&list_url),
            },
            Crumb {
                label: name,
                href: Some(&detail_url),
            },
            Crumb {
                label: act,
                href: None,
            },
        ]),
    }
}

fn journal_entry_crumbs(journal_id: i64, journal_label: &str, entry_label: &str) -> Markup {
    let list_url = JournalListRouteTag.url();
    let journal_url = JournalDetailRouteTag::new(journal_id).url();
    breadcrumbs(&[
        Crumb {
            label: "Journals",
            href: Some(&list_url),
        },
        Crumb {
            label: journal_label,
            href: Some(&journal_url),
        },
        Crumb {
            label: entry_label,
            href: None,
        },
    ])
}

pub(crate) fn journal_detail_menu(id: i64, name: &str, active: &str) -> Markup {
    let menu_title = format!("Journal: {name}");
    let nav = vec![DetailMenuNavItem {
        title: "Journal Detail",
        url: JournalDetailRouteTag::new(id).url(),
        active: active == "detail",
    }];
    detail_sidebar_menu(menu_title, &nav, None, html! {})
}

fn journal_entry_detail_menu(entry_id: i64) -> Markup {
    detail_sidebar_menu(
        format!("Journal entry #{entry_id}"),
        &[DetailMenuNavItem {
            title: "Entry Detail",
            url: JournalEntryDetailRouteTag::new(entry_id).url(),
            active: true,
        }],
        None,
        html! {},
    )
}

#[derive(Clone)]
pub struct JournalRow {
    pub id: i64,
    pub name: String,
    pub is_active: bool,
    pub currency_label: String,
}

#[derive(Clone)]
pub struct JournalEntryRow {
    pub id: i64,
    pub datetime: String,
    pub source_doc_label: String,
    pub source_doc_instance_name: String,
    pub source_doc_url: String,
    pub journal_name: String,
    pub amount: String,
    pub label: String,
}

fn source_doc_instance_cell(name: &str, url: &str) -> Markup {
    if url.is_empty() {
        field_text(FieldText {
            value: name,
            classes: "",
        })
    } else {
        field_link(FieldLink {
            href: url,
            label: name,
            classes: "",
        })
    }
}

#[derive(Clone)]
pub struct JournalEntryItemRow {
    pub datetime: String,
    pub account_id: i64,
    pub account_label: String,
    pub debit: String,
    pub credit: String,
}

fn journal_filter_form(page: &JournalListPage) -> Markup {
    list_filter_builder(ListFilterBuilder {
        fields: &page.fields,
        rows: &page.filters,
        page_size: page.page_size,
        sort: &page.sort,
        attrs: form_hx_get_route(JournalListRouteTag),
        apply_label: "Apply Filters",
        extra: html! {},
    })
}

#[derive(Generic)]
pub struct JournalListPage {
    pub journals: ObjectList<JournalRow>,
    pub fields: Vec<FilterField>,
    pub filters: Vec<FilterClauseView>,
    pub filter_errors: Vec<FilterRowError>,
    pub sort: String,
    pub path_and_query: String,
    pub can_edit: bool,
    pub page_size: u32,
}

impl JournalListPage {
    pub fn render_table(&self) -> Markup {
        let name_sort = column_sort_url(&self.path_and_query, "Name", &self.sort);
        let active_sort = column_sort_url(&self.path_and_query, "Active", &self.sort);
        let name_label = format!("Name{}", sort_indicator(&self.sort, "Name"));
        let active_label = format!("Active{}", sort_indicator(&self.sort, "Active"));
        let headers = [
            TableColumnHeader {
                key: "Name",
                label: &name_label,
                sort_url: Some(&name_sort),
                push_url: true,
            },
            TableColumnHeader {
                key: "Active",
                label: &active_label,
                sort_url: Some(&active_sort),
                push_url: true,
            },
            TableColumnHeader {
                key: "Currency",
                label: "Currency",
                sort_url: None,
                push_url: true,
            },
        ];
        let rows: Vec<TableRow> = self
            .journals
            .items
            .iter()
            .map(|j| {
                let active = if j.is_active { "Yes" } else { "No" };
                TableRow {
                    attrs: row_attr_navigate_route(JournalDetailRouteTag::new(j.id)),
                    cells: vec![
                        field_text(FieldText {
                            value: &j.name,
                            classes: "",
                        }),
                        field_text(FieldText {
                            value: active,
                            classes: "",
                        }),
                        field_text(FieldText {
                            value: &j.currency_label,
                            classes: "",
                        }),
                    ],
                    key: String::new(),
                    children: Vec::new(),
                }
            })
            .collect();
        let mut actions = html! {
            (table_button_filter(TableButtonFilter {
                panel: journal_filter_form(self),
                ..Default::default()
            }))
        };
        if self.can_edit {
            actions = html! {
                (actions)
                (button_modal_form(ButtonModalForm {
                    name: "p_finance_accounts.JournalGenerateForm",
                    href: &JournalGenerateGetRouteTag.url(),
                    form_post_url: &JournalGenerateGetRouteTag.path(),
                    modal_uid: JOURNAL_GENERATE_MODAL.id(),
                    icon_name: Some("document-plus"),
                    classes: "btn-square btn-outline btn-sm",
                    ..Default::default()
                }))
                (button_modal_form(ButtonModalForm {
                    name: "p_finance_accounts.JournalCreateForm",
                    href: &JournalCreateGetRouteTag.url(),
                    form_post_url: &JournalCreateGetRouteTag.path(),
                    modal_uid: JOURNAL_CREATE_MODAL.id(),
                    icon_name: Some("plus"),
                    classes: "btn-square btn-outline btn-sm",
                    ..Default::default()
                }))
            };
        }
        let pagination = render_pagination(
            JOURNAL_TABLE,
            &self.path_and_query,
            self.journals.number,
            self.journals.num_pages,
        );
        super::data_table_with_filter_errors(
            JOURNAL_TABLE,
            "Journals",
            actions,
            &headers,
            &rows,
            pagination,
            &self.path_and_query,
            &self.filter_errors,
        )
    }

    fn body(&self) -> Markup {
        self.render_table()
    }
}

impl RenderAppPane for JournalListPage {
    fn render_pane(&self) -> lariv_core::components::AppLayoutHtml {
        layout_with_sidebar_crumbs(&self.path_and_query, journals_list_crumbs(), self.body())
    }
    fn render_main(&self) -> lariv_core::components::MainContentHtml {
        layout_main_with_crumbs(journals_list_crumbs(), self.body())
    }
}

impl RenderTemplate for JournalListPage {
    fn render(&self, chrome: &ShellChrome) -> Markup {
        app_scaffold(
            "Journals",
            chrome,
            journals_list_crumbs(),
            self.body(),
            &self.path_and_query,
        )
    }
}

#[derive(Generic)]
pub struct JournalDetailPage {
    pub id: i64,
    pub name: String,
    pub is_active: bool,
    pub is_mutable: bool,
    pub currency_id: i64,
    pub currency_label: String,
    pub entries: ObjectList<JournalEntryRow>,
    pub sort: String,
    pub path_and_query: String,
    pub can_edit: bool,
    pub fiscal_years: Vec<FiscalYearOption>,
    pub selected_fiscal_year_start: Option<i32>,
}

impl JournalDetailPage {
    pub fn render_entries_table(&self) -> Markup {
        self.entries_table()
    }

    fn entries_table(&self) -> Markup {
        let id_sort = column_sort_url(&self.path_and_query, "ID", &self.sort);
        let datetime_sort = column_sort_url(&self.path_and_query, "DateTime", &self.sort);
        let id_label = format!("ID{}", sort_indicator(&self.sort, "ID"));
        let datetime_label = format!("Date & time{}", sort_indicator(&self.sort, "DateTime"));
        let headers = [
            TableColumnHeader {
                key: "ID",
                label: &id_label,
                sort_url: Some(&id_sort),
                push_url: false,
            },
            TableColumnHeader {
                key: "DateTime",
                label: &datetime_label,
                sort_url: Some(&datetime_sort),
                push_url: false,
            },
            TableColumnHeader {
                key: "SourceDocumentType",
                label: "Source document type",
                sort_url: None,
                push_url: false,
            },
            TableColumnHeader {
                key: "SourceDocument",
                label: "Source document",
                sort_url: None,
                push_url: false,
            },
            TableColumnHeader {
                key: "Amount",
                label: "Amount",
                sort_url: None,
                push_url: false,
            },
        ];
        let rows: Vec<TableRow> = self
            .entries
            .items
            .iter()
            .map(|e| TableRow {
                attrs: row_attr_navigate_route(JournalEntryDetailRouteTag::new(e.id)),
                cells: vec![
                    field_text(FieldText {
                        value: &e.id.to_string(),
                        classes: "",
                    }),
                    field_text(FieldText {
                        value: &e.datetime,
                        classes: "",
                    }),
                    field_text(FieldText {
                        value: &e.source_doc_label,
                        classes: "",
                    }),
                    source_doc_instance_cell(&e.source_doc_instance_name, &e.source_doc_url),
                    field_text(FieldText {
                        value: &e.amount,
                        classes: "",
                    }),
                ],
                key: String::new(),
                children: Vec::new(),
            })
            .collect();
        let mut actions = html! {};
        if self.can_edit {
            actions = html! {
                (button_modal_form(ButtonModalForm {
                    name: "p_finance_accounts.JournalEntryCreateForm",
                    href: &JournalEntryCreateGetRouteTag::new(self.id).url(),
                    form_post_url: &JournalEntryCreateGetRouteTag::new(self.id).path(),
                    modal_uid: JOURNAL_ENTRY_CREATE_MODAL.id(),
                    icon_name: Some("plus"),
                    classes: "btn-square btn-outline btn-sm",
                    ..Default::default()
                }))
            };
        }
        data_table_list_refresh(
            JOURNAL_TABLE,
            "Journal entries",
            actions,
            &headers,
            &rows,
            html! {},
            &self.path_and_query,
        )
    }

    fn body(&self) -> Markup {
        let active = if self.is_active { "Active" } else { "Inactive" };
        let mutable = if self.is_mutable {
            "Mutable"
        } else {
            "Immutable"
        };
        html! {
            (detail(html! {
                (container_column("", html! {
                    (field_title(FieldTitle { value: &self.name, classes: "" }))
                    (field_text(FieldText {
                        value: &format!("{active} · {mutable}"),
                        classes: "text-base-content/70",
                    }))
                    (label("Currency", field_text(FieldText { value: &self.currency_label, classes: "" })))
                    @if self.can_edit {
                        (container_row("flex gap-2 mt-4", html! {
                            (button_modal_form(ButtonModalForm {
                                name: "p_finance_accounts.JournalEditForm",
                                href: &JournalEditGetRouteTag::new(self.id).url(),
                                form_post_url: &JournalEditPostRouteTag::new(self.id).path(),
                                modal_uid: JOURNAL_EDIT_MODAL.id(),
                                label: "Edit",
                                classes: "btn-outline",
                                ..Default::default()
                            }))
                            (button_modal_form(ButtonModalForm {
                                name: "p_finance_accounts.JournalRegenerateForm",
                                href: &JournalRegenerateGetRouteTag::new(self.id).url(),
                                form_post_url: &JournalRegeneratePostRouteTag::new(self.id).path(),
                                modal_uid: JOURNAL_REGENERATE_MODAL.id(),
                                label: "Regenerate journal",
                                classes: "btn-outline",
                                ..Default::default()
                            }))
                            (button_delete_post_route(
                                JournalCopyPostRouteTag::new(self.id),
                                ButtonDeletePost {
                                    label: "Copy journal",
                                    confirm: "Create a copy of this journal? Its entries are not copied.",
                                    classes: "btn-outline",
                                },
                            ))
                        }))
                    }
                    div class="mt-6" {
                        (fiscal_year_environment_selector(
                            JOURNAL_FISCAL_YEAR_COOKIE,
                            &self.fiscal_years,
                            self.selected_fiscal_year_start,
                        ))
                        (self.entries_table())
                    }
                }))
            }))
        }
    }

    fn menu(&self) -> Markup {
        journal_detail_menu(self.id, &self.name, "detail")
    }
}

impl RenderAppPane for JournalDetailPage {
    fn render_pane(&self) -> lariv_core::components::AppLayoutHtml {
        let crumbs = journal_crumbs(self.id, &self.name, None);
        layout_with_entity_sidebar_crumbs(self.menu(), crumbs, self.body())
    }
    fn render_main(&self) -> lariv_core::components::MainContentHtml {
        layout_main_with_crumbs(journal_crumbs(self.id, &self.name, None), self.body())
    }
}

impl RenderTemplate for JournalDetailPage {
    fn render(&self, chrome: &ShellChrome) -> Markup {
        let crumbs = journal_crumbs(self.id, &self.name, None);
        app_scaffold_with_sidebar("Journal", chrome, self.menu(), crumbs, self.body())
    }
}

#[derive(Generic)]
pub struct JournalEditModalPage {
    pub id: i64,
    pub form_name: String,
    pub name: String,
    pub is_active: bool,
    pub is_mutable: bool,
    pub currency_id: String,
    pub currency_display: String,
    pub error: String,
}

impl JournalEditModalPage {
    pub fn from_model(j: &journal::Model, form_name: String, currency_display: String) -> Self {
        Self {
            id: j.id,
            form_name,
            name: j.name.clone(),
            is_active: j.is_active,
            is_mutable: j.is_mutable,
            currency_id: j.currency_id.to_string(),
            currency_display,
            error: String::new(),
        }
    }
}

impl RenderTemplate for JournalEditModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let delete_url = JournalDeleteGetRouteTag::new(self.id).url();
        modal_keyed(
            JOURNAL_EDIT_MODAL,
            &self.form_name,
            html! {
                h3 class="font-bold text-lg mb-4" { "Edit journal" }
                (form(&CsrfToken::current(), FormOpts {
                    attrs: form_hx_post_url(JOURNAL_EDIT_MODAL, &modal_edit_post_url(
                        JournalEditPostRouteTag::new(self.id),
                        &self.form_name,
                    )),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs: JournalForm::render_inputs(
                        &FormCtx::form::<JournalForm>(CsrfToken::current())
                            .value(JournalFormField::Name, &self.name)
                            .checked(JournalFormField::IsActive, self.is_active)
                            .checked(JournalFormField::IsMutable, self.is_mutable)
                            .value(JournalFormField::CurrencyId, &self.currency_id)
                            .display(JournalFormField::CurrencyId, &self.currency_display),
                    ),
                    actions: html! {
                        (button_submit(ButtonSubmit { label: "Save", ..Default::default() }))
                        (button_modal_form(ButtonModalForm {
                            label: "Delete",
                            icon_name: Some("trash"),
                            name: "p_finance_accounts.JournalDeleteForm",
                            href: &delete_url,
                            form_post_url: &delete_url,
                            modal_uid: JOURNAL_DELETE_MODAL.id(),
                            classes: "btn-error",
                            ..Default::default()
                        }))
                    },
                    ..Default::default()
                }))
            },
        )
    }
}

#[derive(Generic)]
pub struct JournalRegenerateModalPage {
    pub id: i64,
    pub error: String,
}

impl RenderTemplate for JournalRegenerateModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        modal_keyed(
            JOURNAL_REGENERATE_MODAL,
            "",
            form(
                &CsrfToken::current(),
                FormOpts {
                    title: "Regenerate journal",
                    subtitle: "Every source document in this journal is regenerated from its current templates, and its journal entry is overwritten. This cannot be undone.",
                    attrs: form_hx_post_url(
                        JOURNAL_REGENERATE_MODAL,
                        &JournalRegeneratePostRouteTag::new(self.id).path(),
                    ),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs: html! {},
                    actions: html! {
                        (container_row("flex justify-end gap-2 mt-2", html! {
                            (button_submit(ButtonSubmit {
                                label: "Regenerate",
                                classes: "btn-primary",
                                ..Default::default()
                            }))
                        }))
                    },
                    ..Default::default()
                },
            ),
        )
    }
}

#[derive(Generic)]
pub struct JournalCreateModalPage {
    pub form_name: String,
    pub refresh_table: String,
    pub name: String,
    pub is_active: bool,
    pub currency_id: String,
    pub currency_display: String,
    pub error: String,
}

impl RenderTemplate for JournalCreateModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let form_name = if self.form_name.is_empty() {
            "p_finance_accounts.JournalCreateForm"
        } else {
            self.form_name.as_str()
        };
        modal_keyed(
            JOURNAL_CREATE_MODAL,
            "",
            form(
                &CsrfToken::current(),
                FormOpts {
                    title: "Create Journal",
                    subtitle: "Create a new journal",
                    attrs: form_hx_post_url(
                        JOURNAL_CREATE_MODAL,
                        &modal_create_post_url(
                            JournalCreatePostRouteTag,
                            form_name,
                            &self.refresh_table,
                        ),
                    ),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs: JournalCreateForm::render_inputs(
                        &FormCtx::form::<JournalCreateForm>(CsrfToken::current())
                            .value(JournalCreateFormField::Name, &self.name)
                            .checked(JournalCreateFormField::IsActive, self.is_active)
                            .value(JournalCreateFormField::CurrencyId, &self.currency_id)
                            .display(JournalCreateFormField::CurrencyId, &self.currency_display),
                    ),
                    actions: html! {
                        (container_row("flex justify-end gap-2 mt-2", html! {
                            (button_submit(ButtonSubmit {
                                label: "Save Journal",
                                classes: "btn-primary",
                                ..Default::default()
                            }))
                        }))
                    },
                    ..Default::default()
                },
            ),
        )
    }
}

#[derive(Generic)]
pub struct JournalGenerateModalPage {
    pub form_name: String,
    pub refresh_table: String,
    pub name: String,
    pub is_active: bool,
    pub currency_id: String,
    pub currency_display: String,
    pub journal_id: String,
    pub journal_display: String,
    pub error: String,
}

impl RenderTemplate for JournalGenerateModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let form_name = if self.form_name.is_empty() {
            "p_finance_accounts.JournalGenerateForm"
        } else {
            self.form_name.as_str()
        };
        modal_keyed(
            JOURNAL_GENERATE_MODAL,
            "",
            form(
                &CsrfToken::current(),
                FormOpts {
                    title: "Migrate to new journal",
                    subtitle: "Create a journal, rebuild its entries from the current templates, and point every reference to the selected journal at it",
                    attrs: form_hx_post_url(
                        JOURNAL_GENERATE_MODAL,
                        &modal_create_post_url(
                            JournalGeneratePostRouteTag,
                            form_name,
                            &self.refresh_table,
                        ),
                    ),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs: JournalGenerateForm::render_inputs(
                        &FormCtx::form::<JournalGenerateForm>(CsrfToken::current())
                            .value(JournalGenerateFormField::Name, &self.name)
                            .checked(JournalGenerateFormField::IsActive, self.is_active)
                            .value(JournalGenerateFormField::CurrencyId, &self.currency_id)
                            .display(JournalGenerateFormField::CurrencyId, &self.currency_display)
                            .value(JournalGenerateFormField::JournalId, &self.journal_id)
                            .display(JournalGenerateFormField::JournalId, &self.journal_display),
                    ),
                    actions: html! {
                        (container_row("flex justify-end gap-2 mt-2", html! {
                            (button_submit(ButtonSubmit {
                                label: "Migrate to new journal",
                                classes: "btn-primary",
                                ..Default::default()
                            }))
                        }))
                    },
                    ..Default::default()
                },
            ),
        )
    }
}

#[derive(Generic)]
pub struct JournalSelectPage {
    pub journals: ObjectList<JournalRow>,
    pub fields: Vec<FilterField>,
    pub filters: Vec<FilterClauseView>,
    pub filter_errors: Vec<FilterRowError>,
    pub sort: String,
    pub path_and_query: String,
    pub target_input: String,
    pub page_size: u32,
}

impl RenderPickerSelect for JournalSelectPage {
    fn render_table(&self) -> Markup {
        let name_sort = column_sort_url(&self.path_and_query, "Name", &self.sort);
        let name_label = format!("Name{}", sort_indicator(&self.sort, "Name"));
        let headers = [
            TableColumnHeader {
                key: "Name",
                label: &name_label,
                sort_url: Some(&name_sort),
                push_url: false,
            },
            TableColumnHeader {
                key: "Currency",
                label: "Currency",
                sort_url: None,
                push_url: false,
            },
        ];
        let rows: Vec<TableRow> = self
            .journals
            .items
            .iter()
            .map(|j| TableRow {
                attrs: row_attr_select(&self.target_input, &j.id.to_string(), &j.name),
                cells: vec![
                    field_text(FieldText {
                        value: &j.name,
                        classes: "",
                    }),
                    field_text(FieldText {
                        value: &j.currency_label,
                        classes: "",
                    }),
                ],
                key: String::new(),
                children: Vec::new(),
            })
            .collect();
        let target_input = self.target_input.clone();
        let actions = html! {
            (table_button_filter(TableButtonFilter {
                panel: list_filter_builder(ListFilterBuilder {
                    fields: &self.fields,
                    rows: &self.filters,
                    page_size: self.page_size,
                    sort: &self.sort,
                    attrs: form_hx_get_picker_route(JournalSelectRouteTag),
                    apply_label: "Apply",
                    extra: html! {
                        input type="hidden" name="target_input" value=(target_input) {}
                    },
                }),
                ..Default::default()
            }))
        };
        let pagination = render_picker_pagination(
            JOURNAL_SELECT_MODAL,
            &self.path_and_query,
            self.journals.number,
            self.journals.num_pages,
        );
        super::data_table_with_filter_errors(
            JOURNAL_SELECT_TABLE,
            "Select Journal",
            actions,
            &headers,
            &rows,
            pagination,
            &self.path_and_query,
            &self.filter_errors,
        )
    }
}

impl RenderTemplate for JournalSelectPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        self.render_modal(JOURNAL_SELECT_MODAL).into_inner()
    }
}

#[derive(Generic)]
pub struct JournalEntryCreateModalPage {
    pub form_name: String,
    pub refresh_table: String,
    pub journal_id: i64,
    pub journal_name: String,
    pub source_doc_id: String,
    pub source_doc_display: String,
    pub error: String,
}

impl JournalEntryCreateModalPage {
    pub fn new(
        form_name: String,
        refresh_table: String,
        journal_id: i64,
        journal_name: String,
    ) -> Self {
        Self {
            form_name,
            refresh_table,
            journal_id,
            journal_name,
            source_doc_id: String::new(),
            source_doc_display: String::new(),
            error: String::new(),
        }
    }
}

impl RenderTemplate for JournalEntryCreateModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let form_name = if self.form_name.is_empty() {
            "p_finance_accounts.JournalEntryCreateForm"
        } else {
            self.form_name.as_str()
        };
        modal_keyed(
            JOURNAL_ENTRY_CREATE_MODAL,
            "",
            form(
                &CsrfToken::current(),
                FormOpts {
                    title: "Create Journal Entry",
                    subtitle: &format!("New entry — {}", self.journal_name),
                    attrs: form_hx_post_url(
                        JOURNAL_ENTRY_CREATE_MODAL,
                        &modal_create_post_url(
                            JournalEntryCreatePostRouteTag::new(self.journal_id),
                            form_name,
                            &self.refresh_table,
                        ),
                    ),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs: JournalEntryForm::render_inputs(
                        &FormCtx::form::<JournalEntryForm>(CsrfToken::current())
                            .value(JournalEntryFormField::SourceDocId, &self.source_doc_id)
                            .display(JournalEntryFormField::SourceDocId, &self.source_doc_display),
                    ),
                    actions: html! {
                        (container_row("flex justify-end gap-2 mt-2", html! {
                            (button_submit(ButtonSubmit {
                                label: "Save Entry",
                                classes: "btn-primary",
                                ..Default::default()
                            }))
                        }))
                    },
                    ..Default::default()
                },
            ),
        )
    }
}

#[derive(Generic)]
pub struct JournalEntryDetailPage {
    pub id: i64,
    pub datetime: String,
    pub journal_id: i64,
    pub journal_label: String,
    pub source_doc_label: String,
    pub source_doc_instance_name: String,
    pub source_doc_url: String,
    pub items: Vec<JournalEntryItemRow>,
    pub can_mutate: bool,
}

impl JournalEntryDetailPage {
    fn items_table(&self) -> Markup {
        let headers = [
            TableColumnHeader {
                key: "DateTime",
                label: "Date & time",
                sort_url: None,
                push_url: false,
            },
            TableColumnHeader {
                key: "Account",
                label: "Account",
                sort_url: None,
                push_url: false,
            },
            TableColumnHeader {
                key: "Debit",
                label: "Debit",
                sort_url: None,
                push_url: false,
            },
            TableColumnHeader {
                key: "Credit",
                label: "Credit",
                sort_url: None,
                push_url: false,
            },
        ];
        let rows: Vec<TableRow> = self
            .items
            .iter()
            .map(|item| {
                let account_href = AccountDetailRouteTag::new(item.account_id).url();
                TableRow {
                    attrs: lariv_core::components::HtmlAttrs::new(),
                    cells: vec![
                        field_text(FieldText {
                            value: &item.datetime,
                            classes: "",
                        }),
                        field_link(FieldLink {
                            href: &account_href,
                            label: &item.account_label,
                            classes: "",
                        }),
                        field_text(FieldText {
                            value: &item.debit,
                            classes: "tabular-nums",
                        }),
                        field_text(FieldText {
                            value: &item.credit,
                            classes: "tabular-nums",
                        }),
                    ],
                    key: String::new(),
                    children: Vec::new(),
                }
            })
            .collect();
        data_table_list(
            JOURNAL_TABLE,
            "Line items",
            html! {},
            &headers,
            &rows,
            html! {},
        )
    }

    fn body(&self) -> Markup {
        let edit_url = JournalEntryEditGetRouteTag::new(self.id).url();
        let edit_post_url = JournalEntryEditPostRouteTag::new(self.id).path();
        let delete_url = JournalEntryDeleteGetRouteTag::new(self.id).url();
        let actions = if self.can_mutate {
            html! {
                (container_row("flex gap-2", html! {
                    (button_modal_form(ButtonModalForm {
                        label: "Edit",
                        name: "p_finance_accounts.JournalEntryEditForm",
                        href: &edit_url,
                        form_post_url: &edit_post_url,
                        modal_uid: JOURNAL_ENTRY_EDIT_MODAL.id(),
                        classes: "btn-outline",
                        ..Default::default()
                    }))
                    (button_modal_form(ButtonModalForm {
                        label: "Delete",
                        icon_name: Some("trash"),
                        name: "p_finance_accounts.JournalEntryDeleteForm",
                        href: &delete_url,
                        form_post_url: &delete_url,
                        modal_uid: JOURNAL_ENTRY_DELETE_MODAL.id(),
                        classes: "btn-error",
                        ..Default::default()
                    }))
                }))
            }
        } else {
            html! {}
        };
        html! {
            (detail(html! {
                (container_column("", html! {
                    (detail_header(DetailHeader {
                        title: &format!("Journal entry #{}", self.id),
                        actions,
                    }))
                    (field_text(FieldText {
                        value: &self.datetime,
                        classes: "text-base-content/70",
                    }))
                    (label("Journal", field_text(FieldText { value: &self.journal_label, classes: "" })))
                    (label("Source document type", field_text(FieldText { value: &self.source_doc_label, classes: "" })))
                    (label(
                        "Source document",
                        source_doc_instance_cell(&self.source_doc_instance_name, &self.source_doc_url),
                    ))
                    div class="mt-6" {
                        (self.items_table())
                    }
                }))
            }))
        }
    }

    fn menu(&self) -> Markup {
        journal_entry_detail_menu(self.id)
    }
}

impl RenderAppPane for JournalEntryDetailPage {
    fn render_pane(&self) -> lariv_core::components::AppLayoutHtml {
        let entry_label = format!("#{}", self.id);
        let crumbs = journal_entry_crumbs(self.journal_id, &self.journal_label, &entry_label);
        layout_with_entity_sidebar_crumbs(self.menu(), crumbs, self.body())
    }
    fn render_main(&self) -> lariv_core::components::MainContentHtml {
        let entry_label = format!("#{}", self.id);
        layout_main_with_crumbs(
            journal_entry_crumbs(self.journal_id, &self.journal_label, &entry_label),
            self.body(),
        )
    }
}

impl RenderTemplate for JournalEntryDetailPage {
    fn render(&self, chrome: &ShellChrome) -> Markup {
        let entry_label = format!("#{}", self.id);
        let crumbs = journal_entry_crumbs(self.journal_id, &self.journal_label, &entry_label);
        app_scaffold_with_sidebar("Journal Entry", chrome, self.menu(), crumbs, self.body())
    }
}

#[derive(Generic)]
pub struct JournalEntryEditModalPage {
    pub id: i64,
    pub form_name: String,
    pub journal_label: String,
    pub lines: String,
    pub error: String,
    pub can_save: bool,
}

impl RenderTemplate for JournalEntryEditModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let body = if self.can_save {
            let inputs = JournalEntryLinesForm::render_inputs(
                &FormCtx::form::<JournalEntryLinesForm>(CsrfToken::current())
                    .value(JournalEntryLinesFormField::Lines, &self.lines),
            );
            html! {
                h3 class="font-bold text-lg mb-4" { (format!("Edit journal entry #{}", self.id)) }
                p class="text-sm text-base-content/70 mb-4" { (self.journal_label) }
                (form(&CsrfToken::current(), FormOpts {
                    attrs: form_hx_post_url(JOURNAL_ENTRY_EDIT_MODAL, &modal_edit_post_url(
                        JournalEntryEditPostRouteTag::new(self.id),
                        &self.form_name,
                    )),
                    form_error: Some(self.error.as_str()).filter(|e| !e.is_empty()),
                    inputs,
                    actions: html! {
                        (button_submit(ButtonSubmit {
                            label: "Save",
                            classes: "btn-primary",
                            ..Default::default()
                        }))
                    },
                    ..Default::default()
                }))
            }
        } else {
            html! {
                h3 class="font-bold text-lg mb-4" { (format!("Edit journal entry #{}", self.id)) }
                div class="alert alert-warning" {
                    @if self.error.is_empty() {
                        "This journal is immutable."
                    } @else {
                        (self.error)
                    }
                }
            }
        };
        modal_keyed(JOURNAL_ENTRY_EDIT_MODAL, &self.form_name, body)
    }
}

#[derive(Clone)]
pub struct JournalEntryDeleteItem {
    pub kind: String,
    pub label: String,
    pub url: String,
}

#[derive(Generic)]
pub struct JournalEntryDeleteModalPage {
    pub id: i64,
    pub items: Vec<JournalEntryDeleteItem>,
    pub can_delete: bool,
    pub error: Option<String>,
}

impl RenderTemplate for JournalEntryDeleteModalPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        let body = if !self.can_delete {
            let err = self.error.as_deref().unwrap_or("Delete is unavailable.");
            html! {
                h3 class="font-bold text-lg" { "Delete unavailable" }
                div class="alert alert-error my-2 text-sm" { (err) }
            }
        } else {
            let item_list = html! {
                p class="my-2" { "The following items will be permanently deleted:" }
                (container_column("", html! {
                    @for item in &self.items {
                        (label(
                            &item.kind,
                            source_doc_instance_cell(&item.label, &item.url),
                        ))
                    }
                }))
            };
            form(
                &CsrfToken::current(),
                FormOpts {
                    title: "Delete journal entry",
                    subtitle: "This cannot be undone.",
                    attrs: form_hx_post_route(JournalEntryDeletePostRouteTag::new(self.id)),
                    form_error: self.error.as_deref(),
                    inputs: item_list,
                    actions: html! {
                        (button_submit(ButtonSubmit {
                            label: "Confirm Delete",
                            classes: "btn-error",
                            ..Default::default()
                        }))
                    },
                    ..Default::default()
                },
            )
        };
        modal_keyed(JOURNAL_ENTRY_DELETE_MODAL, "", body)
    }
}

#[derive(Generic)]
pub struct JournalEntrySelectPage {
    pub entries: ObjectList<JournalEntryRow>,
    pub target_input: String,
    pub sort: String,
    pub path_and_query: String,
    pub page_size: u32,
}

impl RenderPickerSelect for JournalEntrySelectPage {
    fn render_table(&self) -> Markup {
        let id_sort = column_sort_url(&self.path_and_query, "ID", &self.sort);
        let datetime_sort = column_sort_url(&self.path_and_query, "DateTime", &self.sort);
        let id_label = format!("ID{}", sort_indicator(&self.sort, "ID"));
        let datetime_label = format!("Date & time{}", sort_indicator(&self.sort, "DateTime"));
        let headers = [
            TableColumnHeader {
                key: "ID",
                label: &id_label,
                sort_url: Some(&id_sort),
                push_url: false,
            },
            TableColumnHeader {
                key: "DateTime",
                label: &datetime_label,
                sort_url: Some(&datetime_sort),
                push_url: false,
            },
            TableColumnHeader {
                key: "Journal",
                label: "Journal",
                sort_url: None,
                push_url: false,
            },
        ];
        let rows: Vec<TableRow> = self
            .entries
            .items
            .iter()
            .map(|e| {
                let select_label = if e.label.is_empty() {
                    format!("{} · {}", e.journal_name, e.datetime)
                } else {
                    e.label.clone()
                };
                TableRow {
                    attrs: row_attr_select(&self.target_input, &e.id.to_string(), &select_label),
                    cells: vec![
                        field_text(FieldText {
                            value: &e.id.to_string(),
                            classes: "",
                        }),
                        field_text(FieldText {
                            value: &e.datetime,
                            classes: "",
                        }),
                        field_text(FieldText {
                            value: &e.journal_name,
                            classes: "",
                        }),
                    ],
                    key: String::new(),
                    children: Vec::new(),
                }
            })
            .collect();
        let pagination = render_picker_pagination(
            JOURNAL_ENTRY_SELECT_MODAL,
            &self.path_and_query,
            self.entries.number,
            self.entries.num_pages,
        );
        data_table_list_refresh(
            JOURNAL_ENTRY_SELECT_TABLE,
            "Select Journal Entry",
            html! {},
            &headers,
            &rows,
            pagination,
            &self.path_and_query,
        )
    }
}

impl RenderTemplate for JournalEntrySelectPage {
    fn render(&self, _chrome: &ShellChrome) -> Markup {
        self.render_modal(JOURNAL_ENTRY_SELECT_MODAL).into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_item_account_links_to_account_detail() {
        let page = JournalEntryDetailPage {
            id: 3,
            datetime: "2026-01-01".into(),
            journal_id: 1,
            journal_label: "General".into(),
            source_doc_label: "Invoice".into(),
            source_doc_instance_name: "INV-1".into(),
            source_doc_url: String::new(),
            items: vec![JournalEntryItemRow {
                datetime: "2026-01-01".into(),
                account_id: 42,
                account_label: "1100 — Cash".into(),
                debit: "10.00".into(),
                credit: String::new(),
            }],
            can_mutate: false,
        };
        let html = page.items_table().into_string();
        let href = AccountDetailRouteTag::new(42).url();
        assert!(html.contains(&format!("href=\"{href}\"")), "{html}");
        assert!(html.contains("1100 — Cash"), "{html}");
    }
}
