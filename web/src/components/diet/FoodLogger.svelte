<script lang="ts" module>
  type Mode = 'scan' | 'pantry' | 'quick';
  /** The mode the logger reopens in, for the rest of the session. */
  let lastMode: Mode = 'pantry';
</script>

<script lang="ts">
  // The food logger: one sheet whose steps are browse (Scan | Pantry | Quick add), the portion
  // step, and the food and recipe forms. The camera is the existing BarcodeScannerModal.
  import { untrack } from 'svelte';
  import { defaultMeal, MEAL_LABELS, servingOptions } from '../../lib/diet';
  import { minuteOfDay } from '../../lib/light';
  import { isOwnedFood, rowMeta } from '../../lib/pantry';
  import { diet } from '../../lib/stores/diet.svelte';
  import { pantry } from '../../lib/stores/pantry.svelte';
  import { salo } from '../../lib/state.svelte';
  import { formatFriendlyDate, todayIsoDate } from '../../lib/units';
  import type { FoodDto, MealSlot, RecipeDto } from '../../lib/types';
  import type { PortionUnit, ServingOption } from '../../lib/types/diet';
  import BarcodeScannerModal from '../BarcodeScannerModal.svelte';
  import ModalSheet from '../ModalSheet.svelte';
  import Icon from '../ui/Icon.svelte';
  import SegmentedChoice from '../ui/SegmentedChoice.svelte';
  import TabBar from '../ui/TabBar.svelte';
  import FoodForm from './FoodForm.svelte';
  import PantryPane from './PantryPane.svelte';
  import PortionPicker from './PortionPicker.svelte';
  import QuickAddPane from './QuickAddPane.svelte';
  import RecipeForm from './RecipeForm.svelte';
  import ScanPane from './ScanPane.svelte';

  let {
    open,
    date,
    initialMeal = null,
    onClose,
  }: {
    open: boolean;
    date: string;
    /** null: by the time of day. */
    initialMeal?: MealSlot | null;
    onClose: () => void;
  } = $props();

  type Step = 'browse' | 'portion' | 'food-form' | 'recipe-form';
  const MODES = [
    { value: 'scan', label: 'Scan' },
    { value: 'pantry', label: 'Pantry' },
    { value: 'quick', label: 'Quick add' },
  ];
  const MEALS = Object.entries(MEAL_LABELS).map(([value, label]) => ({ value, label }));

  let step = $state<Step>('browse');
  let mode = $state<Mode>(lastMode);
  let meal = $state<MealSlot>('lunch');

  // Portion step
  let food = $state.raw<FoodDto | null>(null);
  let amount = $state(1);
  let unit = $state<PortionUnit>('g');
  let serving = $state<ServingOption | null>(null);
  let submitting = $state(false);

  // Form steps: each opening remounts its form, so it starts from what it was given.
  let formFood = $state.raw<FoodDto | null>(null);
  let formBarcode = $state<string | null>(null);
  let formFocusUrl = $state(false);
  let formRecipe = $state.raw<RecipeDto | null>(null);
  let formFrom = $state<'browse' | 'portion'>('browse');
  let formKey = $state(0);

  let scannerOpen = $state(false);
  let scanPane = $state<ReturnType<typeof ScanPane> | null>(null);

  $effect(() => {
    if (!open) return;
    untrack(() => {
      step = 'browse';
      mode = lastMode;
      meal = initialMeal ?? defaultMeal(minuteOfDay(new Date()));
      submitting = false;
      scannerOpen = false;
      void pantry.load();
    });
  });

  // A past day (from the Food tab) is named, so nothing lands on the wrong day unseen.
  const logTitle = $derived(
    date === todayIsoDate() ? 'Log food' : `Log food · ${formatFriendlyDate(date, todayIsoDate())}`,
  );
  const title = $derived(
    step === 'portion' && food
      ? food.name
      : step === 'food-form'
        ? formFood
          ? 'Edit food'
          : 'New food'
        : step === 'recipe-form'
          ? formRecipe
            ? 'Edit recipe'
            : 'New recipe'
          : logTitle,
  );
  const owned = $derived(food !== null && isOwnedFood(food, salo.user?.id ?? null));
  const saved = $derived(food !== null && pantry.isSaved(food.id));

  function pickMode(next: string) {
    mode = next as Mode;
    lastMode = mode;
  }

  /** The portion step on a food: its first named serving, else 100 g or ml. */
  function pick(next: FoodDto) {
    const first = next.portions.length > 0 ? (servingOptions(next)[0] ?? null) : null;
    food = next;
    serving = first;
    unit = first ? 'serv' : next.base_unit === 'milliliter' ? 'ml' : 'g';
    amount = first ? 1 : 100;
    submitting = false;
    step = 'portion';
  }

  function openFoodForm(
    target: FoodDto | null,
    from: 'browse' | 'portion',
    opts: { barcode?: string; focusUrl?: boolean } = {},
  ) {
    formFood = target;
    formBarcode = opts.barcode ?? null;
    formFocusUrl = opts.focusUrl ?? false;
    formFrom = from;
    formKey += 1;
    step = 'food-form';
  }

  function openRecipeForm(target: RecipeDto | null, from: 'browse' | 'portion') {
    formRecipe = target;
    formFrom = from;
    formKey += 1;
    step = 'recipe-form';
  }

  function onNew(kind: 'food' | 'recipe' | 'link') {
    if (kind === 'recipe') openRecipeForm(null, 'browse');
    else openFoodForm(null, 'browse', { focusUrl: kind === 'link' });
  }

  function edit() {
    if (!food) return;
    if (owned && food.source === 'recipe') {
      const id = food.id;
      const recipe = pantry.recipes.find((r) => r.food_id === id);
      if (!recipe) {
        salo.toast('This recipe is not on this device yet');
        return;
      }
      openRecipeForm(recipe, 'portion');
    } else {
      openFoodForm(food, 'portion');
    }
  }

  function back() {
    step = step !== 'portion' && formFrom === 'portion' && food ? 'portion' : 'browse';
  }

  function togglePantry() {
    if (!food) return;
    if (saved) pantry.unsave(food.id);
    else pantry.save(food);
  }

  function log(e: SubmitEvent) {
    e.preventDefault();
    if (submitting || !food) return;
    if (!(Number.isFinite(amount) && amount > 0)) {
      salo.toast('Enter an amount above 0');
      return;
    }
    submitting = true;
    diet.logFood({ date, meal, food, amount, unit, serving });
    pantry.noteLogged(food);
    salo.toast(`Logged ${food.name}`);
    onClose();
  }
</script>

<ModalSheet {open} {title} {onClose}>
  {#if step === 'browse'}
    <div class="step">
      <TabBar options={MODES} value={mode} onChange={pickMode} ariaLabel="Log food by" />
      {#if mode === 'scan'}
        <ScanPane
          bind:this={scanPane}
          onScan={() => (scannerOpen = true)}
          onPick={pick}
          onQuickAdd={() => pickMode('quick')}
          onNewFood={(code) => openFoodForm(null, 'browse', { barcode: code ?? undefined })}
        />
      {:else if mode === 'pantry'}
        <PantryPane onPick={pick} {onNew} />
      {:else}
        <QuickAddPane {date} bind:meal onDone={onClose} />
      {/if}
    </div>
  {:else if step === 'portion' && food}
    <form class="step" onsubmit={log} novalidate>
      <div class="top">
        <button type="button" class="back" onclick={back}>
          <Icon name="chevron-left" size={16} />
          Back
        </button>
        <span class="about">{rowMeta(food)}</span>
      </div>

      <div class="field">
        <span class="salo-label">Meal</span>
        <SegmentedChoice
          options={MEALS}
          value={meal}
          onChange={(v) => (meal = v as MealSlot)}
          ariaLabel="Meal"
        />
      </div>

      <PortionPicker {food} bind:amount bind:unit bind:serving />

      <div class="pills">
        {#if !owned}
          <button
            type="button"
            class="salo-btn-secondary pill"
            class:on={saved}
            aria-pressed={saved}
            onclick={togglePantry}
          >
            {#if saved}<Icon name="check" size={16} />In pantry{:else}<Icon name="plus" size={16} />Save to pantry{/if}
          </button>
        {/if}
        <button type="button" class="salo-btn-secondary pill" onclick={edit}>
          <Icon name="edit" size={16} />
          {owned ? 'Edit' : 'Edit a copy'}
        </button>
      </div>

      <button type="submit" class="salo-btn-primary submit" disabled={submitting}>
        Log to {MEAL_LABELS[meal]}
      </button>
    </form>
  {:else if step === 'food-form'}
    <div class="step">
      <div class="top">
        <button type="button" class="back" onclick={back}>
          <Icon name="chevron-left" size={16} />
          Back
        </button>
      </div>
      {#key formKey}
        <FoodForm
          food={formFood}
          barcode={formBarcode}
          focusUrl={formFocusUrl}
          onSaved={pick}
          onDeleted={() => (step = 'browse')}
        />
      {/key}
    </div>
  {:else if step === 'recipe-form'}
    <div class="step">
      <div class="top">
        <button type="button" class="back" onclick={back}>
          <Icon name="chevron-left" size={16} />
          Back
        </button>
      </div>
      {#key formKey}
        <RecipeForm recipe={formRecipe} onSaved={pick} onDeleted={() => (step = 'browse')} />
      {/key}
    </div>
  {/if}
</ModalSheet>

<!-- Beside the sheet, not inside it, so the camera's full-screen layer is never clipped. -->
<BarcodeScannerModal
  open={open && scannerOpen}
  onClose={() => (scannerOpen = false)}
  onDetected={(code) => void scanPane?.lookup(code)}
/>

<style>
  /* The 6px on the right keeps an overlay scrollbar off the right-hand numbers. */
  .step {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-right: 6px;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .back {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    padding: 0 14px 0 8px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: transparent;
    color: var(--cream);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .back:active {
    transform: scale(0.97);
  }

  .back:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .about {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    padding: 0 16px;
    white-space: nowrap;
  }

  .pill.on {
    background: var(--raised);
    box-shadow: var(--shadow-card);
  }

  .submit {
    width: 100%;
  }
</style>
