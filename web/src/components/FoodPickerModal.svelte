<script lang="ts">
  import { api } from '../lib/api';
  import { parseNutritionText } from '../lib/nutritionParser';
  import { cacheFoods, searchCachedFoods } from '../lib/offline';
  import { salo } from '../lib/state.svelte';
  import type { BaseUnit, FoodDto, MealSlot, MeasureUnit } from '../lib/types';
  import { scaleNutrients } from '../lib/units';
  import BarcodeScannerModal from './BarcodeScannerModal.svelte';
  import ModalSheet from './ModalSheet.svelte';

  let {
    open,
    initialMeal = 'lunch',
    onClose,
  }: {
    open: boolean;
    initialMeal?: MealSlot;
    onClose: () => void;
  } = $props();

  let tab = $state<'local' | 'online' | 'quick'>('local');
  let step = $state<'browse' | 'portion' | 'custom'>('browse');

  // Local search
  let query = $state('');
  let results = $state<FoodDto[]>([]);
  let recent = $state<FoodDto[]>([]);
  let searching = $state(false);
  let scannerOpen = $state(false);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  // Explicit online search
  let onlineQuery = $state('');
  let onlineResults = $state<FoodDto[]>([]);
  let searchingOnline = $state(false);
  let onlineSearchedOnce = $state(false);

  // Selected food & portioning
  let selectedFood = $state<FoodDto | null>(null);
  let mealSlot = $state<MealSlot>('lunch');
  let selectedUnitIdx = $state(0);
  let amount = $state(1);
  let submitting = $state(false);

  // Quick calorie add (lazy-day mode)
  let qaKcal = $state('');
  let qaLabel = $state('');
  let qaShowMacros = $state(false);
  let qaProtein = $state('');
  let qaCarbs = $state('');
  let qaFat = $state('');

  // Custom food + URL import + text paste
  let importUrl = $state('');
  let importingUrl = $state(false);
  let pasteText = $state('');
  let pasteIsPerServing = $state(true);
  let showPasteBox = $state(false);
  let cName = $state('');
  let cBrand = $state('');
  let cBaseUnit = $state<BaseUnit>('gram');
  let cPortionLabel = $state('1 serving (100g)');
  let cPortionGrams = $state(100);
  let cKcal = $state(0);
  let cProtein = $state(0);
  let cCarbs = $state(0);
  let cFat = $state(0);
  let cFiber = $state(0);
  let cSugar = $state(0);
  let cSodium = $state(0);

  $effect(() => {
    if (open) {
      tab = 'local';
      step = 'browse';
      query = '';
      onlineQuery = '';
      onlineResults = [];
      onlineSearchedOnce = false;
      mealSlot = initialMeal;
      qaKcal = '';
      qaLabel = '';
      qaProtein = '';
      qaCarbs = '';
      qaFat = '';
      qaShowMacros = false;
      submitting = false;
      void loadInitial();
    }
  });

  async function loadInitial() {
    searching = true;
    try {
      const [rec, base] = await Promise.all([
        api.recentFoods().catch(() => [] as FoodDto[]),
        api.searchFoods('', false),
      ]);
      recent = rec;
      results = base;
      await cacheFoods([...rec, ...base]);
    } catch {
      results = await searchCachedFoods('');
    } finally {
      searching = false;
    }
  }

  function handleSearchInput() {
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => void runSearch(), 220);
  }

  async function runSearch() {
    searching = true;
    try {
      const found = await api.searchFoods(query, true);
      results = found;
      await cacheFoods(found);
    } catch {
      results = await searchCachedFoods(query);
    } finally {
      searching = false;
    }
  }

  async function runOnlineSearch(e?: Event) {
    if (e) e.preventDefault();
    const q = onlineQuery.trim();
    if (q.length < 2) {
      salo.toast('Type at least 2 characters to search online');
      return;
    }
    searchingOnline = true;
    onlineSearchedOnce = true;
    try {
      const found = await api.searchOnlineFoods(q);
      onlineResults = found;
      await cacheFoods(found);
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Online search unavailable');
    } finally {
      searchingOnline = false;
    }
  }

  function prefillCustomFromFood(food: FoodDto) {
    cName = food.name;
    cBrand = food.brand ?? '';
    cBaseUnit = food.base_unit;
    cPortionLabel = food.portions[0]?.label ?? '1 serving (100g)';
    cPortionGrams = food.portions[0]?.gram_weight ?? 100;
    cKcal = Math.round(food.nutrients_per_100.kcal * 10) / 10;
    cProtein = Math.round(food.nutrients_per_100.protein_g * 10) / 10;
    cCarbs = Math.round(food.nutrients_per_100.carbs_g * 10) / 10;
    cFat = Math.round(food.nutrients_per_100.fat_g * 10) / 10;
    cFiber = Math.round(food.nutrients_per_100.fiber_g * 10) / 10;
    cSugar = Math.round(food.nutrients_per_100.sugar_g * 10) / 10;
    cSodium = Math.round(food.nutrients_per_100.sodium_mg);
    step = 'custom';
  }

  async function handleImportUrl() {
    const u = importUrl.trim();
    if (!u) return;
    importingUrl = true;
    try {
      const preview = await api.importFoodUrl(u);
      cName = preview.name;
      cBrand = preview.brand ?? '';
      cBaseUnit = 'gram';
      cPortionLabel = preview.serving_label;
      cPortionGrams = preview.serving_grams;
      cKcal = preview.nutrients_per_100.kcal;
      cProtein = preview.nutrients_per_100.protein_g;
      cCarbs = preview.nutrients_per_100.carbs_g;
      cFat = preview.nutrients_per_100.fat_g;
      cFiber = preview.nutrients_per_100.fiber_g;
      cSugar = preview.nutrients_per_100.sugar_g;
      cSodium = preview.nutrients_per_100.sodium_mg;
      salo.toast('Imported nutrition facts — review & save');
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Could not import URL');
    } finally {
      importingUrl = false;
    }
  }

  function applyPastedText() {
    const parsed = parseNutritionText(pasteText);
    const grams = parsed.serving_grams ?? (cPortionGrams > 0 ? cPortionGrams : 100);
    if (parsed.serving_grams) {
      cPortionGrams = parsed.serving_grams;
      cPortionLabel = `1 serving (${parsed.serving_grams}g)`;
    }
    const factor = pasteIsPerServing ? 100 / grams : 1;
    if (parsed.kcal !== undefined) cKcal = Math.round(parsed.kcal * factor * 10) / 10;
    if (parsed.protein_g !== undefined) cProtein = Math.round(parsed.protein_g * factor * 10) / 10;
    if (parsed.carbs_g !== undefined) cCarbs = Math.round(parsed.carbs_g * factor * 10) / 10;
    if (parsed.fat_g !== undefined) cFat = Math.round(parsed.fat_g * factor * 10) / 10;
    if (parsed.fiber_g !== undefined) cFiber = Math.round(parsed.fiber_g * factor * 10) / 10;
    if (parsed.sugar_g !== undefined) cSugar = Math.round(parsed.sugar_g * factor * 10) / 10;
    if (parsed.sodium_mg !== undefined) cSodium = Math.round(parsed.sodium_mg * factor);
    showPasteBox = false;
    pasteText = '';
    salo.toast('Auto-filled nutrition values');
  }

  async function handleBarcode(code: string) {
    searching = true;
    try {
      const food = await api.lookupBarcode(code);
      await cacheFoods([food]);
      pickFood(food);
      salo.toast(`Found ${food.name}`);
    } catch {
      const cached = await searchCachedFoods(code);
      if (cached.length > 0) {
        pickFood(cached[0]);
      } else {
        salo.toast(`No product found for ${code}`);
      }
    } finally {
      searching = false;
    }
  }

  interface UnitOption {
    label: string;
    unit: MeasureUnit;
  }

  const unitOptions = $derived.by<UnitOption[]>(() => {
    if (!selectedFood) return [];
    const opts: UnitOption[] = selectedFood.portions.map((p) => ({
      label: p.label,
      unit: { type: 'portion', gram_weight: p.gram_weight },
    }));
    if (selectedFood.base_unit === 'milliliter') {
      opts.push(
        { label: '100 ml', unit: { type: 'portion', gram_weight: 100 } },
        { label: '1 ml', unit: { type: 'milliliter' } },
        { label: '1 cup (240ml)', unit: { type: 'cup' } },
        { label: '1 tbsp (15ml)', unit: { type: 'tablespoon' } },
        { label: '1 fl oz', unit: { type: 'fluid_ounce' } },
      );
    } else {
      opts.push(
        { label: '100 g', unit: { type: 'portion', gram_weight: 100 } },
        { label: '1 g', unit: { type: 'gram' } },
        { label: '1 oz', unit: { type: 'ounce' } },
        { label: '1 cup (240g)', unit: { type: 'cup' } },
        { label: '1 tbsp (15g)', unit: { type: 'tablespoon' } },
      );
    }
    return opts;
  });

  const livePreview = $derived.by(() => {
    if (!selectedFood || unitOptions.length === 0) return null;
    const opt = unitOptions[selectedUnitIdx] ?? unitOptions[0];
    return scaleNutrients(selectedFood.nutrients_per_100, Math.max(0.05, amount), opt.unit);
  });

  function pickFood(food: FoodDto) {
    selectedFood = food;
    selectedUnitIdx = 0;
    amount = 1;
    step = 'portion';
  }

  function confirmAdd() {
    if (submitting || !selectedFood || unitOptions.length === 0) return;
    submitting = true;
    const opt = unitOptions[selectedUnitIdx] ?? unitOptions[0];
    const qty = Math.max(0.05, amount);
    const clientUuid = crypto.randomUUID();
    const scaled = scaleNutrients(selectedFood.nutrients_per_100, qty, opt.unit);

    const payload = {
      client_uuid: clientUuid,
      logged_date: salo.activeDate,
      meal_slot: mealSlot,
      food_id: selectedFood.id,
      portion_label: opt.label,
      amount: qty,
      unit: opt.unit,
    };

    salo.logDiaryEntryOptimistic(
      {
        id: clientUuid,
        client_uuid: clientUuid,
        logged_date: salo.activeDate,
        meal_slot: mealSlot,
        food_id: selectedFood.id,
        food_name: selectedFood.name,
        food_source: selectedFood.source,
        portion_label: opt.label,
        amount: qty,
        gram_weight: scaled.grams,
        kcal: scaled.kcal,
        protein_g: scaled.protein_g,
        carbs_g: scaled.carbs_g,
        fat_g: scaled.fat_g,
        fiber_g: scaled.fiber_g,
        sugar_g: scaled.sugar_g,
        sodium_mg: scaled.sodium_mg,
      },
      payload,
    );
    salo.toast(`Added ${selectedFood.name}`);
    onClose();
  }

  function submitQuickAdd(e: Event) {
    e.preventDefault();
    if (submitting) return;
    const kcal = Number(qaKcal);
    if (!Number.isFinite(kcal) || kcal <= 0) {
      salo.toast('Enter calories greater than 0');
      return;
    }
    submitting = true;
    const p = qaProtein.trim() !== '' ? Math.max(0, Number(qaProtein) || 0) : 0;
    const c = qaCarbs.trim() !== '' ? Math.max(0, Number(qaCarbs) || 0) : 0;
    const f = qaFat.trim() !== '' ? Math.max(0, Number(qaFat) || 0) : 0;
    const clientUuid = crypto.randomUUID();
    const label = qaLabel.trim() || 'Quick Add';

    const payload = {
      client_uuid: clientUuid,
      logged_date: salo.activeDate,
      meal_slot: mealSlot,
      label: qaLabel.trim() || null,
      kcal,
      protein_g: qaProtein.trim() !== '' ? p : null,
      carbs_g: qaCarbs.trim() !== '' ? c : null,
      fat_g: qaFat.trim() !== '' ? f : null,
    };

    salo.logQuickAddOptimistic(
      {
        id: clientUuid,
        client_uuid: clientUuid,
        logged_date: salo.activeDate,
        meal_slot: mealSlot,
        food_id: null,
        food_name: label,
        food_source: 'quick_add',
        portion_label: 'Quick Add',
        amount: 1,
        gram_weight: 0,
        kcal,
        protein_g: p,
        carbs_g: c,
        fat_g: f,
        fiber_g: 0,
        sugar_g: 0,
        sodium_mg: 0,
      },
      payload,
    );
    salo.toast(`Added ${Math.round(kcal)} kcal`);
    onClose();
  }

  async function saveCustomFood(e: Event) {
    e.preventDefault();
    if (!cName.trim()) return;
    try {
      const created = await api.createCustomFood({
        name: cName.trim(),
        brand: cBrand.trim() || null,
        barcode: null,
        base_unit: cBaseUnit,
        nutrients_per_100: {
          kcal: cKcal,
          protein_g: cProtein,
          carbs_g: cCarbs,
          fat_g: cFat,
          fiber_g: cFiber,
          sugar_g: cSugar,
          sodium_mg: cSodium,
        },
        portions:
          cPortionGrams > 0 && cPortionLabel.trim()
            ? [{ label: cPortionLabel.trim(), gram_weight: cPortionGrams }]
            : [],
      });
      await cacheFoods([created]);
      pickFood(created);
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Unable to save custom food offline');
    }
  }
</script>

<ModalSheet
  {open}
  title={step === 'custom' ? 'Create Custom Food' : 'Add Food'}
  {onClose}
>
  {#if step === 'browse'}
    <div class="space-y-3">
      <!-- SLEEK 3-TAB MODE SWITCHER -->
      <div class="grid grid-cols-3 gap-1 rounded-xl border border-[var(--border)] bg-[var(--bg-card)] p-1">
        <button
          type="button"
          onclick={() => (tab = 'local')}
          class="rounded-lg py-1.5 text-xs font-bold transition-colors {tab === 'local'
            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'text-[var(--text-muted)]'}"
        >
          My Foods
        </button>
        <button
          type="button"
          onclick={() => {
            tab = 'online';
            if (!onlineQuery && query) onlineQuery = query;
          }}
          class="rounded-lg py-1.5 text-xs font-bold transition-colors {tab === 'online'
            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'text-[var(--text-muted)]'}"
        >
          Online
        </button>
        <button
          type="button"
          onclick={() => (tab = 'quick')}
          class="rounded-lg py-1.5 text-xs font-bold transition-colors {tab === 'quick'
            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'text-[var(--text-muted)]'}"
        >
          Quick Add
        </button>
      </div>

      {#if tab === 'local'}
        <div class="flex gap-2">
          <input
            class="salo-input min-w-0 flex-1"
            bind:value={query}
            oninput={handleSearchInput}
            placeholder="Search Sinigang, Gyudon, Rice, Barcode..."
          />
          <button type="button" class="salo-btn-secondary shrink-0" onclick={() => (scannerOpen = true)}>
            Scan
          </button>
        </div>

        <div class="flex items-center justify-between text-xs text-[var(--text-dim)]">
          <span>{searching ? 'Searching...' : `${results.length} results`}</span>
          <button
            type="button"
            class="font-semibold text-[var(--accent)]"
            onclick={() => (step = 'custom')}
          >
            + Custom / Import URL
          </button>
        </div>

        {#if !query.trim() && recent.length > 0}
          <div class="text-xs font-bold uppercase tracking-wider text-[var(--text-dim)]">
            Recently Logged
          </div>
          {#each recent.slice(0, 4) as food (food.id)}
            <button
              type="button"
              onclick={() => pickFood(food)}
              class="flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2.5 text-left"
            >
              <div class="min-w-0 pr-3">
                <div class="truncate text-sm font-semibold">{food.name}</div>
                <div class="text-xs text-[var(--text-muted)]">{food.brand ?? food.source}</div>
              </div>
              <div class="shrink-0 text-right">
                <div class="text-sm font-bold">
                  {Math.round(
                    (food.nutrients_per_100.kcal * (food.portions[0]?.gram_weight ?? 100)) / 100,
                  )}{' '}
                  kcal
                </div>
                <div class="text-[11px] text-[var(--text-dim)]">
                  {food.portions[0]?.label.replace(/\s*\([^)]*\)/, '') ?? '100g'}
                </div>
              </div>
            </button>
          {/each}
        {/if}

        <div class="space-y-2">
          {#each results as food (food.id)}
            <button
              type="button"
              onclick={() => pickFood(food)}
              class="flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2.5 text-left hover:border-[var(--accent)]"
            >
              <div class="min-w-0 pr-3">
                <div class="truncate text-sm font-semibold">{food.name}</div>
                <div class="text-xs text-[var(--text-muted)]">{food.brand ?? food.source}</div>
              </div>
              <div class="shrink-0 text-right">
                <div class="text-sm font-bold">
                  {Math.round(
                    (food.nutrients_per_100.kcal * (food.portions[0]?.gram_weight ?? 100)) / 100,
                  )}{' '}
                  kcal
                </div>
                <div class="text-[11px] text-[var(--text-dim)]">
                  {food.portions[0]?.label.replace(/\s*\([^)]*\)/, '') ?? '100g'}
                </div>
              </div>
            </button>
          {/each}
        </div>
      {:else if tab === 'online'}
        <form onsubmit={runOnlineSearch} class="flex gap-2">
          <input
            class="salo-input min-w-0 flex-1"
            bind:value={onlineQuery}
            placeholder="Search Open Food Facts & USDA..."
          />
          <button type="submit" class="salo-btn-primary w-auto shrink-0 px-4" disabled={searchingOnline}>
            {searchingOnline ? '...' : 'Search'}
          </button>
        </form>

        <div class="flex items-center justify-between text-xs text-[var(--text-dim)]">
          <span>Queries Open Food Facts &amp; USDA via your server</span>
          <button
            type="button"
            class="font-semibold text-[var(--accent)]"
            onclick={() => (step = 'custom')}
          >
            Import URL
          </button>
        </div>

        {#if searchingOnline}
          <div class="py-8 text-center text-xs text-[var(--text-muted)]">
            Searching nutrition databases...
          </div>
        {:else if onlineSearchedOnce && onlineResults.length === 0}
          <div class="salo-card text-center text-xs text-[var(--text-muted)]">
            No online matches found. Try broader keywords or use{' '}
            <button
              type="button"
              class="font-semibold text-[var(--accent)]"
              onclick={() => (step = 'custom')}
            >
              Import URL / Paste Text
            </button>.
          </div>
        {:else}
          <div class="space-y-2">
            {#each onlineResults as food (food.id)}
              <div class="flex items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2.5">
                <button
                  type="button"
                  onclick={() => pickFood(food)}
                  class="min-w-0 flex-1 text-left"
                >
                  <div class="truncate text-sm font-semibold">{food.name}</div>
                  <div class="mt-0.5 flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
                    <span class="rounded bg-[var(--bg-card-2)] px-1.5 py-0.5 text-[10px] font-bold uppercase">
                      {food.source === 'openfoodfacts' ? 'OFF' : 'USDA'}
                    </span>
                    <span class="truncate">{food.brand ?? ''}</span>
                  </div>
                </button>
                <div class="flex shrink-0 items-center gap-2">
                  <div class="text-right">
                    <div class="text-sm font-bold">{Math.round(food.nutrients_per_100.kcal)}</div>
                    <div class="text-[10px] text-[var(--text-dim)]">/ 100{food.base_unit === 'milliliter' ? 'ml' : 'g'}</div>
                  </div>
                  <button
                    type="button"
                    class="salo-btn-secondary px-2.5 py-1 text-xs"
                    onclick={() => prefillCustomFromFood(food)}
                    title="Customize before saving"
                  >
                    Edit
                  </button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        <!-- QUICK CALORIE ADD (LAZY-DAY MODE) -->
        <form onsubmit={submitQuickAdd} class="space-y-3">
          <div>
            <label class="mb-1 block text-xs text-[var(--text-dim)]" for="qa-meal">Meal</label>
            <select id="qa-meal" class="salo-select" bind:value={mealSlot}>
              <option value="breakfast">Breakfast</option>
              <option value="lunch">Lunch</option>
              <option value="dinner">Dinner</option>
              <option value="snack">Snacks</option>
            </select>
          </div>

          <div>
            <label class="mb-1 block text-xs text-[var(--text-dim)]" for="qa-kcal">
              Calories (kcal)
            </label>
            <input
              id="qa-kcal"
              type="number"
              min="1"
              step="1"
              class="salo-input text-lg font-bold"
              bind:value={qaKcal}
              placeholder="e.g. 550"
              required
            />
          </div>

          <div>
            <label class="mb-1 block text-xs text-[var(--text-dim)]" for="qa-label">
              Note / Name (optional)
            </label>
            <input
              id="qa-label"
              class="salo-input"
              bind:value={qaLabel}
              placeholder="e.g. Takeout lunch, Party snack"
            />
          </div>

          <button
            type="button"
            class="salo-btn-secondary w-full text-xs"
            onclick={() => (qaShowMacros = !qaShowMacros)}
          >
            Optional: Add Protein / Carbs / Fat {qaShowMacros ? '▴' : '▾'}
          </button>

          {#if qaShowMacros}
            <div class="grid grid-cols-3 gap-2">
              <input
                type="number"
                min="0"
                step="0.1"
                class="salo-input"
                bind:value={qaProtein}
                placeholder="Protein (g)"
              />
              <input
                type="number"
                min="0"
                step="0.1"
                class="salo-input"
                bind:value={qaCarbs}
                placeholder="Carbs (g)"
              />
              <input
                type="number"
                min="0"
                step="0.1"
                class="salo-input"
                bind:value={qaFat}
                placeholder="Fat (g)"
              />
            </div>
          {/if}

          <button type="submit" disabled={submitting} class="salo-btn-primary w-full disabled:opacity-50">
            {submitting ? 'Adding...' : 'Add Calories'}
          </button>
        </form>
      {/if}
    </div>
  {:else if step === 'portion' && selectedFood}
    <div class="space-y-3">
      <button
        type="button"
        class="salo-btn-secondary text-xs"
        onclick={() => (step = 'browse')}
      >
        &lsaquo; Back
      </button>

      <div class="salo-card mb-0">
        <div class="text-base font-bold">{selectedFood.name}</div>
        <div class="mt-0.5 text-xs text-[var(--text-muted)]">
          {selectedFood.brand ?? selectedFood.source} · {Math.round(selectedFood.nutrients_per_100.kcal)} kcal / 100{selectedFood.base_unit === 'milliliter' ? 'ml' : 'g'}
        </div>
      </div>

      <div>
        <label class="mb-1 block text-xs text-[var(--text-dim)]" for="fp-meal">Meal</label>
        <select id="fp-meal" class="salo-select" bind:value={mealSlot}>
          <option value="breakfast">Breakfast</option>
          <option value="lunch">Lunch</option>
          <option value="dinner">Dinner</option>
          <option value="snack">Snacks</option>
        </select>
      </div>

      <div>
        <label class="mb-1 block text-xs text-[var(--text-dim)]" for="fp-unit">Serving / Unit</label>
        <select id="fp-unit" class="salo-select" bind:value={selectedUnitIdx}>
          {#each unitOptions as opt, idx}
            <option value={idx}>{opt.label}</option>
          {/each}
        </select>
      </div>

      <div>
        <div class="mb-1 text-xs text-[var(--text-dim)]">Amount</div>
        <div class="mb-2 flex gap-1.5">
          {#each [0.5, 1, 1.5, 2] as q}
            <button
              type="button"
              onclick={() => (amount = q)}
              class="flex-1 rounded-xl border py-1.5 text-xs font-semibold {amount === q
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-card)]'}"
            >
              {q}
            </button>
          {/each}
        </div>
        <input type="number" step="0.1" min="0.05" class="salo-input" bind:value={amount} />
      </div>

      {#if livePreview}
        <div class="rounded-2xl bg-[var(--bg-card-2)] p-3">
          <div class="mb-1 flex items-center justify-between">
            <span class="text-sm font-bold">Calories</span>
            <span class="text-base font-extrabold text-[var(--accent)]">
              {Math.round(livePreview.kcal)} kcal
            </span>
          </div>
          <div class="text-xs text-[var(--text-muted)]">
            Protein <strong>{livePreview.protein_g.toFixed(1)}g</strong> · Carbs{' '}
            <strong>{livePreview.carbs_g.toFixed(1)}g</strong> · Fat{' '}
            <strong>{livePreview.fat_g.toFixed(1)}g</strong>
          </div>
        </div>
      {/if}

      <button
        type="button"
        disabled={submitting}
        class="salo-btn-primary w-full disabled:opacity-50"
        onclick={confirmAdd}
      >
        {submitting ? 'Adding...' : 'Add to Diary'}
      </button>
    </div>
  {:else}
    <!-- CUSTOM FOOD + URL IMPORTER + TEXT PASTE -->
    <form onsubmit={saveCustomFood} class="space-y-3">
      <div class="flex items-center justify-between">
        <button type="button" class="salo-btn-secondary text-xs" onclick={() => (step = 'browse')}>
          &lsaquo; Back
        </button>
        <button
          type="button"
          class="text-xs font-semibold text-[var(--accent)]"
          onclick={() => (showPasteBox = !showPasteBox)}
        >
          {showPasteBox ? 'Hide Text Paste' : 'Paste Nutrition Text'}
        </button>
      </div>

      <!-- IMPORT FROM WEBPAGE URL -->
      <div class="rounded-2xl border border-[var(--border)] bg-[var(--bg-card)] p-2.5">
        <div class="mb-1.5 text-[11px] font-semibold text-[var(--text-muted)]">
          Import from Recipe / Food URL
        </div>
        <div class="flex gap-2">
          <input
            class="salo-input min-w-0 flex-1 text-xs"
            bind:value={importUrl}
            placeholder="https://panlasangpinoy.com/... or any recipe link"
          />
          <button
            type="button"
            class="salo-btn-secondary shrink-0 text-xs"
            disabled={importingUrl}
            onclick={handleImportUrl}
          >
            {importingUrl ? '...' : 'Fetch'}
          </button>
        </div>
      </div>

      {#if showPasteBox}
        <div class="rounded-2xl border border-[var(--border)] bg-[var(--bg-card)] p-2.5 space-y-2">
          <textarea
            rows="3"
            class="salo-input text-xs"
            bind:value={pasteText}
            placeholder="Paste text like: Calories 420, Protein 28g, Carbs 35g, Fat 18g, Sodium 780mg, Serving (350g)"
          ></textarea>
          <div class="flex items-center justify-between gap-2">
            <label class="flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
              <input type="checkbox" bind:checked={pasteIsPerServing} />
              <span>Values are per serving</span>
            </label>
            <button type="button" class="salo-btn-secondary py-1 text-xs" onclick={applyPastedText}>
              Auto-Fill
            </button>
          </div>
        </div>
      {/if}

      <input class="salo-input" bind:value={cName} placeholder="Food name" required />
      <div class="grid grid-cols-2 gap-2">
        <input class="salo-input" bind:value={cBrand} placeholder="Brand (optional)" />
        <select class="salo-select" bind:value={cBaseUnit}>
          <option value="gram">Per 100g</option>
          <option value="milliliter">Per 100ml</option>
        </select>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-kcal">kcal / 100</label>
          <input id="cf-kcal" type="number" step="0.1" min="0" class="salo-input" bind:value={cKcal} />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-p">Protein (g)</label>
          <input id="cf-p" type="number" step="0.1" min="0" class="salo-input" bind:value={cProtein} />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-c">Carbs (g)</label>
          <input id="cf-c" type="number" step="0.1" min="0" class="salo-input" bind:value={cCarbs} />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-f">Fat (g)</label>
          <input id="cf-f" type="number" step="0.1" min="0" class="salo-input" bind:value={cFat} />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-fib">Fiber (g)</label>
          <input id="cf-fib" type="number" step="0.1" min="0" class="salo-input" bind:value={cFiber} />
        </div>
        <div>
          <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="cf-sod">Sodium (mg)</label>
          <input id="cf-sod" type="number" step="1" min="0" class="salo-input" bind:value={cSodium} />
        </div>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <input class="salo-input" bind:value={cPortionLabel} placeholder="Serving label" />
        <input type="number" min="1" class="salo-input" bind:value={cPortionGrams} placeholder="Grams" />
      </div>
      <button type="submit" class="salo-btn-primary w-full">Save &amp; Select</button>
    </form>
  {/if}
</ModalSheet>

<BarcodeScannerModal
  open={scannerOpen}
  onClose={() => (scannerOpen = false)}
  onDetected={(code) => void handleBarcode(code)}
/>
