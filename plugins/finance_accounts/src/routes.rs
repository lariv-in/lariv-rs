use super::{
    handlers,
    keys::{
        ACCOUNT_DELETE_MODAL, ACCOUNT_JOURNAL_ENTRIES_TABLE, ACCOUNT_JOURNAL_ENTRY_ITEMS_TABLE,
        ACCOUNT_SELECT_MODAL, ACCOUNT_SELECT_TABLE, ACCOUNT_TABLE, CURRENCY_DELETE_MODAL,
        CURRENCY_SELECT_MODAL, CURRENCY_SELECT_TABLE, CURRENCY_TABLE,
        CUSTOM_SOURCE_DOC_DELETE_MODAL, CUSTOM_SOURCE_DOC_INDEX_TABLE,
        CUSTOM_SOURCE_DOC_TEMPLATE_DELETE_MODAL, CUSTOM_SOURCE_DOC_TEMPLATE_SELECT_MODAL,
        CUSTOM_SOURCE_DOC_TEMPLATE_SELECT_TABLE, CUSTOM_SOURCE_DOC_TEMPLATE_TABLE,
        JOURNAL_DELETE_MODAL, JOURNAL_ENTRY_DELETE_MODAL, JOURNAL_ENTRY_SELECT_MODAL,
        JOURNAL_ENTRY_SELECT_TABLE, JOURNAL_SELECT_MODAL, JOURNAL_SELECT_TABLE, JOURNAL_TABLE,
        SOURCE_DOC_SELECT_MODAL, SOURCE_DOC_SELECT_TABLE,
    },
};

pub struct FinanceAccountsView;

pub struct FinanceAccountsMutate;

/// Saving `/finance/preferences`. Empty allowlist: superuser only.
pub struct FinanceAccountsPreferencesMutate;

lariv_core::define_plugin_routes! {
    plugin: FinanceAccountsTag;
    prefix: "/dashboard";
    routes: [
        get FinanceDefaultRouteTag, "/finance", handlers::accounts::list, fragment(ACCOUNT_TABLE), authorize(FinanceAccountsView, []);
        get AccountCreateGetRouteTag, "/finance/accounts/create", handlers::accounts::create_get, modal, authorize(FinanceAccountsMutate, []);
        post AccountCreatePostRouteTag, "/finance/accounts/create", handlers::accounts::create_post, authorize(FinanceAccountsMutate, []);
        get AccountSelectRouteTag, "/finance/accounts/select", handlers::accounts::select, fk_select(ACCOUNT_SELECT_TABLE, ACCOUNT_SELECT_MODAL), authorize(FinanceAccountsView, []);
        get AccountDetailRouteTag, "/finance/accounts/{id}", handlers::accounts::detail, authorize(FinanceAccountsView, []);
        get AccountJournalEntriesRouteTag, "/finance/accounts/{id}/journal-entries", handlers::accounts::journal_entries, fragment(ACCOUNT_JOURNAL_ENTRIES_TABLE), authorize(FinanceAccountsView, []);
        get AccountJournalEntryItemsRouteTag, "/finance/accounts/{id}/journal-entry-items", handlers::accounts::journal_entry_items, fragment(ACCOUNT_JOURNAL_ENTRY_ITEMS_TABLE), authorize(FinanceAccountsView, []);
        get AccountEditGetRouteTag, "/finance/accounts/{id}/edit", handlers::accounts::edit_get, modal, authorize(FinanceAccountsMutate, []);
        post AccountEditPostRouteTag, "/finance/accounts/{id}/edit", handlers::accounts::edit_post, authorize(FinanceAccountsMutate, []);
        get AccountDeleteGetRouteTag, "/finance/accounts/{id}/delete", handlers::accounts::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post AccountDeletePostRouteTag, "/finance/accounts/{id}/delete", bare handlers::accounts::delete_post, fragment(ACCOUNT_DELETE_MODAL), authorize(FinanceAccountsMutate, []);

        get CurrencyListRouteTag, "/finance/currencies", handlers::currencies::list, fragment(CURRENCY_TABLE), authorize(FinanceAccountsView, []);
        get CurrencyCreateGetRouteTag, "/finance/currencies/create", handlers::currencies::create_get, modal, authorize(FinanceAccountsMutate, []);
        post CurrencyCreatePostRouteTag, "/finance/currencies/create", handlers::currencies::create_post, authorize(FinanceAccountsMutate, []);
        get CurrencySelectRouteTag, "/finance/currencies/select", handlers::currencies::select, fk_select(CURRENCY_SELECT_TABLE, CURRENCY_SELECT_MODAL), authorize(FinanceAccountsView, []);
        get CurrencyDetailRouteTag, "/finance/currencies/{id}", handlers::currencies::detail, authorize(FinanceAccountsView, []);
        get CurrencyEditGetRouteTag, "/finance/currencies/{id}/edit", handlers::currencies::edit_get, modal, authorize(FinanceAccountsMutate, []);
        post CurrencyEditPostRouteTag, "/finance/currencies/{id}/edit", handlers::currencies::edit_post, authorize(FinanceAccountsMutate, []);
        get CurrencyDeleteGetRouteTag, "/finance/currencies/{id}/delete", handlers::currencies::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post CurrencyDeletePostRouteTag, "/finance/currencies/{id}/delete", bare handlers::currencies::delete_post, fragment(CURRENCY_DELETE_MODAL), authorize(FinanceAccountsMutate, []);

        get JournalListRouteTag, "/finance/journals", handlers::journals::list, fragment(JOURNAL_TABLE), authorize(FinanceAccountsView, []);
        get JournalCreateGetRouteTag, "/finance/journals/create", handlers::journals::create_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalCreatePostRouteTag, "/finance/journals/create", handlers::journals::create_post, authorize(FinanceAccountsMutate, []);
        get JournalGenerateGetRouteTag, "/finance/journals/generate", handlers::journals::generate_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalGeneratePostRouteTag, "/finance/journals/generate", handlers::journals::generate_post, authorize(FinanceAccountsMutate, []);
        get JournalSelectRouteTag, "/finance/journals/select", handlers::journals::select, fk_select(JOURNAL_SELECT_TABLE, JOURNAL_SELECT_MODAL), authorize(FinanceAccountsView, []);
        get JournalDetailRouteTag, "/finance/journals/{id}", handlers::journals::detail, authorize(FinanceAccountsView, []);
        get JournalEditGetRouteTag, "/finance/journals/{id}/edit", handlers::journals::edit_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalEditPostRouteTag, "/finance/journals/{id}/edit", handlers::journals::edit_post, authorize(FinanceAccountsMutate, []);
        get JournalRegenerateGetRouteTag, "/finance/journals/{id}/regenerate", handlers::journals::regenerate_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalRegeneratePostRouteTag, "/finance/journals/{id}/regenerate", handlers::journals::regenerate_post, authorize(FinanceAccountsMutate, []);
        post JournalCopyPostRouteTag, "/finance/journals/{id}/copy", bare handlers::journals::copy_post, redirect, authorize(FinanceAccountsMutate, []);
        get JournalDeleteGetRouteTag, "/finance/journals/{id}/delete", handlers::journals::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalDeletePostRouteTag, "/finance/journals/{id}/delete", bare handlers::journals::delete_post, fragment(JOURNAL_DELETE_MODAL), authorize(FinanceAccountsMutate, []);

        get CustomSourceDocIndexRouteTag, "/finance/custom-source-docs", handlers::custom_source_docs::index, fragment(CUSTOM_SOURCE_DOC_INDEX_TABLE), authorize(FinanceAccountsView, []);
        get CustomSourceDocIndexCreateGetRouteTag, "/finance/custom-source-docs/create", handlers::custom_source_docs::index_create_get, modal, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocIndexCreatePostRouteTag, "/finance/custom-source-docs/create", handlers::custom_source_docs::index_create_post, authorize(FinanceAccountsMutate, []);
        get CustomSourceDocTemplateVariablesRouteTag, "/finance/custom-source-docs/create/template-variables", bare handlers::custom_source_docs::template_variables, raw, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocFillJournalLinesRouteTag, "/finance/custom-source-docs/create/fill-journal-lines", bare handlers::custom_source_docs::fill_journal_lines, raw, authorize(FinanceAccountsMutate, []);
        get CustomSourceDocDetailRouteTag, "/finance/custom-source-docs/{id}", handlers::custom_source_docs::detail, authorize(FinanceAccountsView, []);
        get CustomSourceDocEditGetRouteTag, "/finance/custom-source-docs/{id}/edit", handlers::custom_source_docs::edit_get, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocEditPostRouteTag, "/finance/custom-source-docs/{id}/edit", handlers::custom_source_docs::edit_post, authorize(FinanceAccountsMutate, []);
        get CustomSourceDocDeleteGetRouteTag, "/finance/custom-source-docs/{id}/delete", handlers::custom_source_docs::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocDeletePostRouteTag, "/finance/custom-source-docs/{id}/delete", bare handlers::custom_source_docs::delete_post, fragment(CUSTOM_SOURCE_DOC_DELETE_MODAL), authorize(FinanceAccountsMutate, []);

        get CustomSourceDocTemplateListRouteTag, "/finance/transaction-templates", handlers::custom_source_doc_templates::list, fragment(CUSTOM_SOURCE_DOC_TEMPLATE_TABLE), authorize(FinanceAccountsView, []);
        get CustomSourceDocTemplateCreateGetRouteTag, "/finance/transaction-templates/create", handlers::custom_source_doc_templates::create_get, modal, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocTemplateCreatePostRouteTag, "/finance/transaction-templates/create", handlers::custom_source_doc_templates::create_post, authorize(FinanceAccountsMutate, []);
        get CustomSourceDocTemplateDetailRouteTag, "/finance/transaction-templates/{id}", handlers::custom_source_doc_templates::detail, authorize(FinanceAccountsView, []);
        get CustomSourceDocTemplateSelectRouteTag, "/finance/transaction-templates/select", handlers::custom_source_doc_templates::select, fk_select(CUSTOM_SOURCE_DOC_TEMPLATE_SELECT_TABLE, CUSTOM_SOURCE_DOC_TEMPLATE_SELECT_MODAL), authorize(FinanceAccountsView, []);
        get CustomSourceDocTemplateEditGetRouteTag, "/finance/transaction-templates/{id}/edit", handlers::custom_source_doc_templates::edit_get, modal, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocTemplateEditPostRouteTag, "/finance/transaction-templates/{id}/edit", handlers::custom_source_doc_templates::edit_post, authorize(FinanceAccountsMutate, []);
        get CustomSourceDocTemplateDeleteGetRouteTag, "/finance/transaction-templates/{id}/delete", handlers::custom_source_doc_templates::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post CustomSourceDocTemplateDeletePostRouteTag, "/finance/transaction-templates/{id}/delete", bare handlers::custom_source_doc_templates::delete_post, fragment(CUSTOM_SOURCE_DOC_TEMPLATE_DELETE_MODAL), authorize(FinanceAccountsMutate, []);

        get JournalEntryCreateGetRouteTag, "/finance/journals/{journal_id}/entries/create", handlers::journal_entries::create_get, param journal_id: i64, modal, authorize(FinanceAccountsMutate, []);
        post JournalEntryCreatePostRouteTag, "/finance/journals/{journal_id}/entries/create", handlers::journal_entries::create_post, param journal_id: i64, authorize(FinanceAccountsMutate, []);
        get JournalEntryDetailRouteTag, "/finance/journal-entries/{id}", handlers::journal_entries::detail, authorize(FinanceAccountsView, []);
        get JournalEntryEditGetRouteTag, "/finance/journal-entries/{id}/edit", handlers::journal_entries::edit_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalEntryEditPostRouteTag, "/finance/journal-entries/{id}/edit", handlers::journal_entries::edit_post, authorize(FinanceAccountsMutate, []);
        get JournalEntryDeleteGetRouteTag, "/finance/journal-entries/{id}/delete", handlers::journal_entries::delete_get, modal, authorize(FinanceAccountsMutate, []);
        post JournalEntryDeletePostRouteTag, "/finance/journal-entries/{id}/delete", bare handlers::journal_entries::delete_post, fragment(JOURNAL_ENTRY_DELETE_MODAL), authorize(FinanceAccountsMutate, []);
        get JournalEntrySelectRouteTag, "/finance/journal-entries/select", handlers::journal_entries::select, fk_select(JOURNAL_ENTRY_SELECT_TABLE, JOURNAL_ENTRY_SELECT_MODAL), authorize(FinanceAccountsView, []);
        get SourceDocSelectRouteTag, "/finance/source-docs/select", handlers::source_docs::select, fk_select(SOURCE_DOC_SELECT_TABLE, SOURCE_DOC_SELECT_MODAL), authorize(FinanceAccountsView, []);

        get AccountingPreferencesRouteTag, "/finance/preferences", handlers::preferences::get, authorize(FinanceAccountsView, []);
        post AccountingPreferencesPostRouteTag, "/finance/preferences", handlers::preferences::post, authorize(FinanceAccountsPreferencesMutate, []);
    ]
}
