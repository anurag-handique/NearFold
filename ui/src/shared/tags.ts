/** Letters of every language, with the signs that belong to them, such as the vowels and joiners of Hindi. */
const OTHERS = /(?![\p{L}\p{M} ]|\u200c|\u200d)./gsu;

/** What a new tag can have. Tags from before this rule keep their names. */
export const MAX_TAG = 50;
export const TAG_RULE = "Tags can only have letters and spaces.";

export const onlyLetters = (text: string): string => text.replaceAll(/\s/gu, " ").replaceAll(OTHERS, "");
