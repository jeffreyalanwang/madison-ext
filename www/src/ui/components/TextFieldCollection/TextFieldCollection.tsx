import { Add, Close } from "@material-symbols-svg/react"
import type { StateAndSetter } from "../../state/StateAndSetter.ts"
import { HoverActionInputField } from "../HoverActionInputField"
import { IconButton } from "../IconButton"
import { useEffect, useRef } from "react"
import './TextFieldCollection.css'

export function TextFieldCollection({ state, setState, placeholder }: StateAndSetter<readonly string[]> & {
    placeholder?: string
}) {

    const lastItemRef = useRef<HTMLInputElement | null>(null)
    const stateLengthRef = useRef(state.length)
    useEffect(() => {
        if (state.length > stateLengthRef.current) {
            lastItemRef.current?.focus()
        }
        stateLengthRef.current = state.length
    }, [state.length])

    return <div className='items-container'>
        {state.map((text, i) =>
            <HoverActionInputField
                key={i}
                type="text"
                value={text}
                ref={i === state.length - 1 ? lastItemRef : undefined}
                placeholder={state.slice(0, i).every(Boolean) ? placeholder : undefined}
                onChange={ev => setState(state =>
                    state.toSpliced(i, 1, ev.target.value)
                )}
            >
                {state.length > 1 &&
                    <Close
                        onClick={() => setState(state =>
                            state.toSpliced(i, 1)
                        )}
                    />
                }
            </HoverActionInputField>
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