import React from "react"
import "./IconButton.css"

export function IconButton(props: React.ButtonHTMLAttributes<HTMLButtonElement>) {
    return (
        <button
            {...props}
            className={(props.className ?? '') + ' icon-button'}
        >{props.children}</button>
    );
}