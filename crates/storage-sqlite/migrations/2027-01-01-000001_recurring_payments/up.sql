-- Payments and income that come back at a fixed interval: subscriptions, bills,
-- salaries. Declared once; each due date becomes an ordinary activity.

CREATE TABLE spending_recurring_payments (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    account_id TEXT NOT NULL,
    is_income INTEGER NOT NULL DEFAULT 0,
    -- In the account's currency.
    amount TEXT NOT NULL,
    taxonomy_id TEXT,
    category_id TEXT,
    -- JSON array of spending_people ids.
    person_ids TEXT NOT NULL DEFAULT '[]',
    interval_months INTEGER NOT NULL,
    -- Due dates are counted from this day, so a payment of the 31st comes back to
    -- the 31st after a shorter month.
    anchor_date TEXT NOT NULL,
    -- NULL once the last payment is recorded.
    next_due_date TEXT,
    end_date TEXT,
    -- 0: the amount varies, so the user confirms each payment.
    auto_record INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

-- Categories a household needs that the first list left out.
INSERT OR IGNORE INTO taxonomy_categories (id, taxonomy_id, parent_id, name, key, color, icon, sort_order) VALUES
  ('cat_taxes',  'spending_categories', NULL, 'Taxes',             'taxes',  '#7A6A53', 'FileText', 14),
  ('cat_family', 'spending_categories', NULL, 'Children & Family', 'family', '#C77B58', 'User',     15);

INSERT OR IGNORE INTO taxonomy_categories (id, taxonomy_id, parent_id, name, key, color, icon, sort_order) VALUES
  ('cat_taxes_regional',         'spending_categories', 'cat_taxes',         'Regional & Local Taxes',   'taxes_regional',         '#7A6A53', 'Building',      1),
  ('cat_taxes_federal',          'spending_categories', 'cat_taxes',         'Federal Taxes',            'taxes_federal',          '#7A6A53', 'FileText',      2),
  ('cat_taxes_preparation',      'spending_categories', 'cat_taxes',         'Tax Return Preparation',   'taxes_preparation',      '#7A6A53', 'Receipt',       3),
  ('cat_family_allowance',       'spending_categories', 'cat_family',        'Pocket Money',             'family_allowance',       '#C77B58', 'Banknote',      1),
  ('cat_family_childcare',       'spending_categories', 'cat_family',        'Childcare',                'family_childcare',       '#C77B58', 'Smile',         2),
  ('cat_housing_condo',          'spending_categories', 'cat_housing',       'Condominium Fees',         'housing_condo',          '#A35742', 'Building',      6),
  ('cat_housing_waste',          'spending_categories', 'cat_housing',       'Waste Collection',         'housing_waste',          '#A35742', 'Truck',         7),
  ('cat_bills_tv_license',       'spending_categories', 'cat_bills',         'TV & Radio License',       'bills_tv_license',       '#4F6B92', 'Tv',            5),
  ('cat_transport_registration', 'spending_categories', 'cat_transport',     'Registration & Plates',    'transport_registration', '#7B96C9', 'FileText',      7),
  ('cat_transport_tolls',        'spending_categories', 'cat_transport',     'Tolls & Vignettes',        'transport_tolls',        '#7B96C9', 'Receipt',       8),
  ('cat_transport_tires',        'spending_categories', 'cat_transport',     'Tires',                    'transport_tires',        '#7B96C9', 'Car',           9),
  ('cat_entertainment_lottery',  'spending_categories', 'cat_entertainment', 'Lottery',                  'entertainment_lottery',  '#B0552E', 'Target',        6),
  ('cat_education_tuition',      'spending_categories', 'cat_education',     'Tuition & Courses',        'education_tuition',      '#24837B', 'GraduationCap', 1),
  ('cat_education_supplies',     'spending_categories', 'cat_education',     'Books & Supplies',         'education_supplies',     '#24837B', 'FileText',      2),
  ('cat_education_driving',      'spending_categories', 'cat_education',     'Driving Lessons',          'education_driving',      '#24837B', 'Car',           3),
  ('cat_travel_transport',       'spending_categories', 'cat_travel',        'Travel Transport',         'travel_transport',       '#3171B2', 'Plane',         1),
  ('cat_travel_lodging',         'spending_categories', 'cat_travel',        'Lodging',                  'travel_lodging',         '#3171B2', 'Home',          2),
  ('cat_travel_food',            'spending_categories', 'cat_travel',        'Food While Traveling',     'travel_food',            '#3171B2', 'UtensilsCrossed', 3),
  ('cat_travel_activities',      'spending_categories', 'cat_travel',        'Activities & Souvenirs',   'travel_activities',      '#3171B2', 'ShoppingBag',   4),
  ('cat_gifts_presents',         'spending_categories', 'cat_gifts',         'Presents',                 'gifts_presents',         '#AF3029', 'Gift',          1),
  ('cat_gifts_donations',        'spending_categories', 'cat_gifts',         'Donations',                'gifts_donations',        '#AF3029', 'Heart',         2),
  ('cat_fees_exchange',          'spending_categories', 'cat_fees',          'Currency Exchange Fees',   'fees_exchange',          '#9C998E', 'Globe',         5),
  ('cat_fees_fines',             'spending_categories', 'cat_fees',          'Fines',                    'fees_fines',             '#9C998E', 'AlertCircle',   6),
  ('cat_fees_documents',         'spending_categories', 'cat_fees',          'Official Documents',       'fees_documents',         '#9C998E', 'FileText',      7),
  ('cat_income_family_benefit',  'income_sources',      'cat_income_other',  'Family Allowances',        'income_family_benefit',  '#9C998E', 'User',          5);

-- Both are needs in the budget, when its default group is still there.
INSERT OR IGNORE INTO budget_group_assignments (id, group_id, taxonomy_id, category_id, is_system)
SELECT 'b0c5a3de-5f0e-4f0c-9a8e-6a1f0d7c2e11', id, 'spending_categories', 'cat_taxes', 1
FROM budget_groups WHERE id = '032ecb02-5912-42e8-9724-2cd566fc08d5';
INSERT OR IGNORE INTO budget_group_assignments (id, group_id, taxonomy_id, category_id, is_system)
SELECT 'e1d7f6b2-3c49-4b7a-8f25-91c4a7de5b32', id, 'spending_categories', 'cat_family', 1
FROM budget_groups WHERE id = '032ecb02-5912-42e8-9724-2cd566fc08d5';
