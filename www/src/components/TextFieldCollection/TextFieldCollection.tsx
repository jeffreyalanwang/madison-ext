import { Add, Close } from "@material-symbols-svg/react"
import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { HoverActionInputField } from "../HoverActionInputField"
import { IconButton } from "../IconButton"
import './TextFieldCollection.css'
import { useId, useState } from "react"
import type { KeyedArray } from "../../state/KeyedArray.ts"
import { ABORT_SYMBOL, debouncedCallback, useSingleBy, useUpdatedRef } from "../../data/behavior"

export interface TextFieldCollectionInputEvents {
    /**
     * Will be debounced + deduplicated internally by `TextFieldCollection`.
     * @param index 
     * @param signal 
     * @returns 
     */
    getSuggestions: (index: number, signal: AbortSignal) => Promise<string[]>
}

interface TextFieldCollectionProps extends StateAndSetter<KeyedArray<string>>, TextFieldCollectionInputEvents {
    placeholder?: string
}

export function TextFieldCollection({ 
    state, setState, 
    getSuggestions,
    placeholder,
}: TextFieldCollectionProps) {
    const firstEmptyIdx = state.entries.findIndex(([_key, text]) => !text)

    return <div className='items-container'>
        {state.entries.map(([key, text], i) => 
            <SingleTextField
                key={key}
                {...StateAndSetter.child(
                    setState,
                    text,
                    (p, c) => p.replacing(i, c)
                )}
                placeholder={i === firstEmptyIdx ? placeholder : undefined}
                autoFocus={i > 1} // do not autofocus the first one, which is there on page load
                onRemove={
                    state.length > 1 
                    ? () => setState(state => state.toSpliced(i, 1)) 
                    : undefined
                }
                getSuggestions={signal => getSuggestions(i, signal)}
            />
        )}
        <IconButton
            onClick={() => setState(state =>
                state.concat("")
            )}
        >
            <Add/>
        </IconButton>
    </div>
}

interface SingleTextField extends StateAndSetter<string> {
    /**
     * If not specified, no remove button is shown.
     */
    onRemove?: () => void
    getSuggestions: (signal: AbortSignal) => Promise<string[]>
    placeholder?: string
    autoFocus: boolean
}

function SingleTextField({ 
    state, setState, 
    getSuggestions, onRemove, 
    placeholder, autoFocus,
}: SingleTextField) {
    const id = useId()
    const [suggestions, setSuggestions] = useState<readonly string[]>()

    const getSuggestionsRef = useUpdatedRef(getSuggestions)
    const updateSuggestionsCallback = useSingleBy(() => debouncedCallback(async signal => {
        try {
            let suggestions = await getSuggestionsRef.current(signal)
            setSuggestions(suggestions)
        } catch (e: any) {
            if (e === ABORT_SYMBOL) console.debug("Canceled callback")
            else throw e
        }
    }))

    return <>
        <HoverActionInputField
            type="text"
            name="package-name"
            placeholder={placeholder}
            autoFocus={autoFocus}

            value={state}
            onChange={ev => {
                setState(ev.target.value)
                updateSuggestionsCallback()
            }}

            list={`${id}-list`}
            onFocus={updateSuggestionsCallback}
            onBlur={() => updateSuggestionsCallback.cancel()}
        >
            {onRemove &&
                <Close onClick={onRemove} />
            }
        </HoverActionInputField>
        <datalist
            id={`${id}-list`}
        >
            {suggestions && suggestions.map((suggestion, i) =>
                <option 
                    key={i}
                >
                    {suggestion}
                </option>
            )}
        </datalist>
    </>
}