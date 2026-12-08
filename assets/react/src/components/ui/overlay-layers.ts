// Body portals share one stacking scale. Floating controls, card previews,
// and toasts must clear both the dialog backdrop and its content wrapper.
export const overlayLayers = { dialog: 1100, floating: 1200, toast: 1300 } as const
