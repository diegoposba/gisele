/** Plus grande longueur ronde (1, 2 ou 5 fois une puissance de dix) qui tient dans `maxPixels`. */
export function scaleBar(metersPerPixel: number, maxPixels = 100) {
  const limit = metersPerPixel * maxPixels;
  const power = 10 ** Math.floor(Math.log10(limit));
  const meters = ([5, 2, 1].find((step) => step * power <= limit) ?? 1) * power;
  return { meters, pixels: meters / metersPerPixel };
}
