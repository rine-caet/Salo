// Which sub-tab of Food is showing: Food or Weight. Callers that used to open the Weight tab
// set `dietSub.value = 'weight'` and switch to the diet tab.
export type DietSub = 'food' | 'weight';

class DietSubState {
  value = $state<DietSub>('food');

  /** Opens Food › Weight. The caller still switches the app to the diet tab. */
  openWeight() {
    this.value = 'weight';
  }
}

export const dietSub = new DietSubState();
