import { useState } from "react"

export interface StateAndSetter<T> {
    state: T,
    setState: React.Dispatch<React.SetStateAction<T>>
}

export function useStateAndSetter<T>(initialValue: T | (() => T)): StateAndSetter<T> {
    const [state, setState] = useState(initialValue)
    return { state, setState }
}

type Selector<T, R> = (arg: T) => R

interface StateAndSetterConstructor {
    child<P, T>(
        updateParent: React.Dispatch<React.SetStateAction<P>>,
        child: T,
        copyParentWithChild: (parentState: P, childState: T) => P,
    ): StateAndSetter<T>

    child<P, T>(
        parent: StateAndSetter<P>,
        getChild: T | Selector<P, T>,
        copyParentWithChild: (parentState: P, childState: T) => P,
    ): StateAndSetter<T>
}

function callIfFunction<T, A>(ssa: T | Selector<A, T>, arg: A): T {
    if (typeof ssa === 'function') {
        // @ts-ignore | This is how React does it
        return ssa(arg)
    } else {
        return ssa
    }
}

/**
 * Returns a SetStateAction callback.
 * @param updateParent 
 * @param getChild 
 * @param copyParentWithChild 
 * @returns 
 */
function childSsaCallback<P, T>(
    updateParent: React.Dispatch<React.SetStateAction<P>>,
    getChild: T | Selector<P, T>,
    copyParentWithChild: (parentState: P, childState: T) => P,
): React.Dispatch<React.SetStateAction<T>> {
    return childTransform => {
        updateParent(parentState => {
            const oldChildState = callIfFunction(getChild, parentState)
            const newChildState = callIfFunction(childTransform, oldChildState)
            return copyParentWithChild(parentState, newChildState)
        })
    }
}

export const StateAndSetter: StateAndSetterConstructor = {
    child<P, T>(
        parent: React.Dispatch<React.SetStateAction<P>> | StateAndSetter<P>,
        getChild: T | Selector<P, T>,
        copyParentWithChild: (parentState: P, childState: T) => P,
    ): StateAndSetter<T> {
        const setParentState = 'setState' in parent
            ? parent.setState
            : parent
        const currChildState = 'state' in parent
            ? callIfFunction(getChild, parent.state)
            : (getChild as T)
        return {
            state: currChildState,
            setState: childSsaCallback(
                setParentState,
                getChild,
                copyParentWithChild,
            ),
        }
    }
}
