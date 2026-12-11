# ICU word-segmenter data

`segmenter.postcard.br` is the data search reads to split Chinese and Japanese text into words. It is a postcard blob made by `icu4x-datagen` at the version of `icu_segmenter` in `Cargo.lock`, then brotli-compressed at quality 11:

```sh
icu4x-datagen --format blob --locales und \
  --markers SegmenterBreakWordV1 SegmenterBreakWordOverrideV1 SegmenterBreakGraphemeClusterV1 SegmenterDictionaryAutoV1 SegmenterLstmAutoV1 \
  --attribute-filter 'segmenter=/^(cjdict)?$/' --out segmenter.postcard
```

The attribute filter keeps the Chinese/Japanese dictionary and leaves the LSTM marker empty: only Han runs are segmented, so the models for Southeast Asian scripts would never be read. The marker itself has to be present, because the segmenter refuses a provider that lacks it. After regenerating, update the digest in `src/infra/packs.rs`.
